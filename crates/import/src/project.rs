//! Opening a React, Preact, Solid, Vue, Svelte or Astro project's source as a site (`docs/design.md` §12.1
//! item 3, WC-14c2, WC-14d1 and WC-14d2).
//!
//! A folder with a `package.json` that names `astro`, `svelte` or `@sveltejs/kit`, `vue` or `nuxt`, `solid-js`,
//! `react` or `preact` (the first of them in that order wins) is a project. Its pages are the files under
//! `src/pages/`, `pages/`, `app/` (React) and `src/routes/` (SvelteKit) that return JSX or are `.vue`, `.svelte`
//! or `.astro` files, routed by their names, or `src/App.<ext>` when no folder holds a page (not for Astro);
//! each page's JSX, or its template, becomes an element tree (`jsx`, `template`) that goes through `page::read`
//! as a page of HTML does, so tags, content rules, classes and styles are the HTML importer's. What can't be
//! drawn becomes islands and page code, so exporting the site back to its own target loses nothing.
//!
//! Input is hostile. Every file is read through the caller's `read_file`, never `node_modules`, a folder or
//! file that starts with a dot, or a symbolic link (at any part of a path); a file over
//! [`MAX_PROJECT_FILE_BYTES`] isn't read, nor more than [`MAX_PROJECT_FILES`] files or [`MAX_FOLDER_BYTES`]
//! bytes in all. Nothing is run, and nothing here recurses over the elements.

use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use webcraft_htmlread::{Element, Limits, Node, Tree, parse};
use webcraft_model::{IslandSyntax, PageCode, Site, valid_slug};

use crate::folder::{FolderError, Skip, Skipped, read_folder};
use crate::jsx::{self, Ctx, Jx, Loader, Parsed, Returned, State, slice};
use crate::page::{Island, NAME_ATTR};
use crate::report::Report;
use crate::template::{self, ConstDecl, Dialect, Plan, PropValue, Sfc, Title};
use crate::{ImportReport, Input, assemble, sheet};

/// The largest file read, in bytes: a source file, a stylesheet, a page's shell.
pub const MAX_PROJECT_FILE_BYTES: u64 = 1024 * 1024;
/// The most files read from one project, besides `package.json`.
pub const MAX_PROJECT_FILES: usize = 2000;

/// What opening a folder gives: the site, what wasn't kept, and the files that weren't read.
pub type Opened = (Site, ImportReport, Vec<Skipped>);

/// How the files of a pages folder are routed.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Style {
    /// Each file is a page, named by its path (`src/pages`, `pages`).
    Files,
    /// A `page.*` file in each folder (Next's `app`).
    App,
    /// A `+page.svelte` file in each folder (SvelteKit's `src/routes`).
    Kit,
    /// Each `.astro` file is a page, named by its path; names that start with `_` are left out.
    Astro,
    /// Eleventy and Jekyll: any file of the folder, named by its path.
    Site,
}

/// The language a project's source is written for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Flavour {
    React,
    Solid,
    Vue,
    Svelte,
    Astro,
    Eleventy,
    Jekyll,
    Hugo,
    Askama,
    Zola,
}

impl Flavour {
    /// Eleventy, Jekyll, Hugo, askama and Zola: sites of template files, which are found by walking a folder.
    fn is_site(self) -> bool {
        matches!(self, Flavour::Eleventy | Flavour::Jekyll | Flavour::Hugo | Flavour::Askama | Flavour::Zola)
    }

    /// The folders pages are read from, in this order.
    fn roots(self) -> &'static [(&'static str, Style)] {
        match self {
            Flavour::React | Flavour::Solid => &[("src/pages", Style::Files), ("pages", Style::Files), ("app", Style::App)],
            Flavour::Vue => &[("src/pages", Style::Files), ("pages", Style::Files)],
            Flavour::Svelte => &[("src/pages", Style::Files), ("pages", Style::Files), ("src/routes", Style::Kit)],
            Flavour::Astro => &[("src/pages", Style::Astro)],
            Flavour::Eleventy | Flavour::Jekyll | Flavour::Hugo | Flavour::Askama | Flavour::Zola => &[],
        }
    }

    fn name(self) -> &'static str {
        match self {
            Flavour::React => "React",
            Flavour::Solid => "Solid",
            Flavour::Vue => "Vue",
            Flavour::Svelte => "Svelte",
            Flavour::Astro => "Astro",
            Flavour::Eleventy => "Eleventy",
            Flavour::Jekyll => "Jekyll",
            Flavour::Hugo => "Hugo",
            Flavour::Askama => "askama",
            Flavour::Zola => "Zola",
        }
    }

    /// The reader for the files of a framework that has its own syntax.
    fn dialect(self) -> Option<Dialect> {
        match self {
            Flavour::Vue => Some(Dialect::Vue),
            Flavour::Svelte => Some(Dialect::Svelte),
            Flavour::Astro => Some(Dialect::Astro),
            Flavour::React | Flavour::Solid | Flavour::Eleventy | Flavour::Jekyll | Flavour::Hugo | Flavour::Askama | Flavour::Zola => None,
        }
    }

    /// The extensions of a source file of this flavour.
    fn extensions(self) -> &'static [&'static str] {
        match self {
            Flavour::React | Flavour::Solid => &[".tsx", ".jsx", ".js"],
            Flavour::Vue => &[".vue"],
            Flavour::Svelte => &[".svelte"],
            Flavour::Astro => &[".astro"],
            Flavour::Eleventy | Flavour::Jekyll => &[".njk", ".liquid", ".html"],
            Flavour::Hugo | Flavour::Askama | Flavour::Zola => &[".html"],
        }
    }
}

/// What `package.json` says: the flavour (`None` when it names none of the frameworks), the other frameworks
/// it names, and the name.
struct Manifest {
    flavour: Option<Flavour>,
    others: Vec<Flavour>,
    name: Option<String>,
}

fn manifest(text: &str) -> Manifest {
    let Ok(json) = serde_json::from_str::<serde_json::Value>(text) else { return Manifest { flavour: None, others: Vec::new(), name: None } };
    let names = |key: &str| json.get(key).and_then(|d| d.as_object()).map(|o| o.keys().cloned().collect::<Vec<_>>()).unwrap_or_default();
    let all: Vec<String> = names("dependencies").into_iter().chain(names("devDependencies")).collect();
    let has = |n: &str| all.iter().any(|d| d == n);
    // In the order the first one wins.
    let named: Vec<Flavour> = [
        (Flavour::Astro, has("astro")),
        (Flavour::Svelte, has("svelte") || has("@sveltejs/kit")),
        (Flavour::Vue, has("vue") || has("nuxt")),
        (Flavour::Solid, has("solid-js")),
        (Flavour::React, has("react") || has("preact")),
        (Flavour::Eleventy, has("@11ty/eleventy")),
    ]
    .into_iter()
    .filter_map(|(flavour, named)| named.then_some(flavour))
    .collect();
    Manifest {
        flavour: named.first().copied(),
        others: named.get(1..).unwrap_or(&[]).to_vec(),
        name: json.get("name").and_then(|n| n.as_str()).map(str::to_owned),
    }
}

/// Reads `package.json` of `dir`, if it is an ordinary file of a fair size.
fn read_manifest(dir: &Path, read_file: &mut dyn FnMut(&Path) -> Result<String, String>) -> Option<String> {
    read_small(dir, "package.json", read_file)
}

/// A file at the top of `dir` (`package.json`, `Cargo.toml`, `askama.toml`), if it is an ordinary file of a fair size.
fn read_small(dir: &Path, name: &str, read_file: &mut dyn FnMut(&Path) -> Result<String, String>) -> Option<String> {
    let path = dir.join(name);
    let meta = fs::symlink_metadata(&path).ok()?;
    if !meta.is_file() || meta.len() > crate::limits::project_file_bytes() {
        return None;
    }
    read_file(&path).ok()
}

/// Opens the folder `dir`: a project when its `package.json` names a framework, else a folder of HTML pages
/// and a stylesheet ([`read_folder`]). The one function the command line and the editor open a folder with;
/// each passes its own way of reading one file, and says the reasons in its own words.
pub fn open_folder(dir: &Path, mut read_file: impl FnMut(&Path) -> Result<String, String>) -> Result<Opened, FolderError> {
    if let Some(Manifest { flavour: Some(flavour), others, name }) = detect(dir, &mut read_file) {
        return read_project(dir, &mut read_file, flavour, &others, name);
    }
    let files = read_folder(dir, read_file)?;
    let (site, report) = crate::import(&files.pages, &files.css);
    Ok((site, report, files.skipped))
}

/// Reads the project in `dir`. The folder needs a `package.json` that names a framework; without one it is
/// [`FolderError::NoProjectPages`].
pub fn read(dir: &Path, mut read_file: impl FnMut(&Path) -> Result<String, String>) -> Result<Opened, FolderError> {
    match detect(dir, &mut read_file) {
        Some(Manifest { flavour: Some(flavour), others, name }) => read_project(dir, &mut read_file, flavour, &others, name),
        _ => Err(FolderError::NoProjectPages),
    }
}

/// The Eleventy config files, any of which may say what `.html` files are.
const ELEVENTY_CONFIGS: [&str; 4] = ["eleventy.config.js", "eleventy.config.mjs", "eleventy.config.cjs", ".eleventy.js"];

/// Whether `rel` under `dir` is an ordinary file (not a link).
fn is_plain_file(dir: &Path, rel: &str) -> bool {
    fs::symlink_metadata(dir.join(rel)).is_ok_and(|m| m.is_file())
}

/// The Hugo config files, the first of which found is read.
const HUGO_CONFIGS: [&str; 4] = ["hugo.toml", "hugo.yaml", "hugo.json", "config.toml"];

/// Whether `rel` under `dir` is a folder (not a link).
fn is_plain_dir(dir: &Path, rel: &str) -> bool {
    fs::symlink_metadata(dir.join(rel)).is_ok_and(|m| m.is_dir())
}

/// What `Cargo.toml` says, read as lines of text and never run: whether `[dependencies]` names `askama`, and the
/// package's name.
fn cargo_askama(text: &str) -> (bool, Option<String>) {
    let (mut section, mut names, mut name) = (String::new(), false, None);
    for line in text.lines() {
        let line = line.trim();
        if let Some(header) = line.strip_prefix('[') {
            section = header.trim_end().trim_end_matches(']').trim().to_owned();
            names |= section == "dependencies.askama";
            continue;
        }
        let Some((key, value)) = line.split_once('=') else { continue };
        let key = key.trim();
        match section.as_str() {
            "dependencies" => names |= key == "askama" || key.strip_prefix("askama.").is_some(),
            "package" if key == "name" && name.is_none() => name = template::scalar(value).ok().filter(|n| !n.is_empty()),
            _ => {}
        }
    }
    (names, name)
}

/// Where askama looks for templates: the first of `dirs` in `askama.toml` (read as lines of text), else `templates`.
/// The count of the folders named beyond the first, and why a name wasn't taken.
struct AskamaDirs {
    dir: String,
    more: usize,
    bad: Option<String>,
}

fn askama_dirs(dir: &Path, read_file: &mut dyn FnMut(&Path) -> Result<String, String>) -> AskamaDirs {
    let mut found = AskamaDirs { dir: "templates".to_owned(), more: 0, bad: None };
    let Some(text) = read_small(dir, "askama.toml", read_file) else { return found };
    let mut lines = text.lines();
    while let Some(line) = lines.next() {
        let Some(rest) = line.trim().strip_prefix("dirs").map(str::trim_start).and_then(|r| r.strip_prefix('=')) else { continue };
        // The array may run over several lines, up to its `]`.
        let mut array = rest.to_owned();
        let mut more_lines = 0usize;
        while !array.contains(']') && more_lines < 64 {
            let Some(next) = lines.next() else { break };
            array.push('\n');
            array.push_str(next);
            more_lines = more_lines.saturating_add(1);
        }
        let mut names: Vec<String> = Vec::new();
        let mut rest = array.as_str();
        while let Some(open) = rest.find('"') {
            let after = rest.get(open.saturating_add(1)..).unwrap_or("");
            let Some(close) = after.find('"') else { break };
            names.push(after.get(..close).unwrap_or("").to_owned());
            rest = after.get(close.saturating_add(1)..).unwrap_or("");
        }
        found.more = names.len().saturating_sub(1);
        if let Some(first) = names.into_iter().next() {
            match join_rel("", &first).filter(|j| !first.starts_with('/') && !first.contains(':') && !j.contains("//")) {
                Some(path) => found.dir = path,
                None => found.bad = Some(first),
            }
        }
        break;
    }
    found
}

/// Whether `dir` is laid out as a Zola site: `config.toml` is its only config, beside a `templates/` folder and no
/// `layouts/` (Hugo's). Zola and Hugo share the file name; the Zola export writes this layout.
fn zola(dir: &Path) -> bool {
    is_plain_file(dir, "config.toml")
        && is_plain_dir(dir, "templates")
        && !is_plain_dir(dir, "layouts")
        && !HUGO_CONFIGS.iter().filter(|c| **c != "config.toml").any(|c| is_plain_file(dir, c))
}

/// The attributes that hold an address, as the Zola export rewrites them. `srcset` holds several, each with its size.
const ZOLA_ADDRESSES: [&str; 6] = ["href", "src", "action", "poster", "formaction", "srcset"];

/// The addresses of a Zola page as the site holds them: the export writes a page's address as its folder
/// (`/about/`) and every other address of the site from the top (`/hero.png`), since Zola serves each page from
/// a folder of its own, so a folder of a page (or `/`) is the page's file again and the rest lose their first `/`.
/// What starts `//`, a scheme or `#`, or no `/`, is as it was. Elements are walked with a list, not by recursion.
fn zola_addresses(tree: &mut Tree, pages: &BTreeSet<String>) {
    let mut todo: Vec<&mut Node> = tree.children.iter_mut().collect();
    while let Some(node) = todo.pop() {
        let Node::Element(el) = node else { continue };
        for (key, value) in &mut el.attrs {
            if key == "srcset" {
                *value = value
                    .split(',')
                    .map(|candidate| {
                        let candidate = candidate.trim();
                        match candidate.split_once(char::is_whitespace) {
                            Some((url, size)) => [zola_address(url, pages).as_str(), " ", size.trim()].concat(),
                            None => zola_address(candidate, pages),
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
            } else if ZOLA_ADDRESSES.contains(&key.as_str()) {
                *value = zola_address(value, pages);
            }
        }
        todo.extend(el.children.iter_mut());
    }
}

/// One address of a Zola page as the site holds it ([`zola_addresses`]).
fn zola_address(value: &str, pages: &BTreeSet<String>) -> String {
    let Some(path) = value.strip_prefix('/').filter(|p| !p.starts_with('/')) else { return value.to_owned() };
    let cut = path.find(['?', '#']).unwrap_or(path.len());
    let (path, rest) = path.split_at(cut);
    if path.is_empty() {
        return ["index.html", rest].concat();
    }
    if let Some(stem) = path.strip_suffix('/').filter(|s| !s.contains('/') && pages.contains(*s)) {
        return [stem, ".html", rest].concat();
    }
    [path, rest].concat()
}

/// What kind of project `dir` is: what `package.json` names (the frameworks of source files, then Eleventy); else
/// an Eleventy config file (a project WebCraft writes for Eleventy has no `package.json`), else a Jekyll
/// `_config.yml` or `_config.toml` at the top, else a Zola site ([`zola`]) with a `content/` folder, else a Hugo
/// config beside a `content/` or `layouts/` folder, else a `Cargo.toml` that names askama beside its templates
/// folder.
fn detect(dir: &Path, read_file: &mut dyn FnMut(&Path) -> Result<String, String>) -> Option<Manifest> {
    let found = read_manifest(dir, read_file).map(|text| manifest(&text));
    if let Some(m) = found.as_ref().filter(|m| m.flavour.is_some()) {
        return Some(Manifest { flavour: m.flavour, others: m.others.clone(), name: m.name.clone() });
    }
    let mut name = found.and_then(|m| m.name);
    let site = if ELEVENTY_CONFIGS.iter().any(|c| is_plain_file(dir, c)) {
        Flavour::Eleventy
    } else if ["_config.yml", "_config.toml"].iter().any(|c| is_plain_file(dir, c)) {
        Flavour::Jekyll
    } else if zola(dir) && is_plain_dir(dir, "content") {
        Flavour::Zola
    } else if HUGO_CONFIGS.iter().any(|c| is_plain_file(dir, c)) && (is_plain_dir(dir, "content") || is_plain_dir(dir, "layouts")) && !zola(dir) {
        Flavour::Hugo
    } else if let Some((true, package)) = read_small(dir, "Cargo.toml", read_file).map(|t| cargo_askama(&t))
        && is_plain_dir(dir, &askama_dirs(dir, read_file).dir)
    {
        name = name.or(package);
        Flavour::Askama
    } else {
        return None;
    };
    Some(Manifest { flavour: Some(site), others: Vec::new(), name })
}

/// A file of the project that was read.
struct File {
    rel: String,
    /// TypeScript with JSX (`.tsx`), or JavaScript with JSX.
    tsx: bool,
    parsed: Option<Parsed>,
    /// A `.vue`, `.svelte`, `.astro` or template file, read (shared, so that what many pages are shown with isn't
    /// copied for each).
    sfc: Option<Rc<Sfc>>,
    /// Why it couldn't be parsed.
    error: Option<String>,
}

/// A piece of the site's stylesheet, in the order they are read.
enum Css {
    /// A file of the project.
    File(String),
    /// A `<style>` block's rules.
    Text(String),
}

struct Project<'f> {
    dir: PathBuf,
    read: &'f mut dyn FnMut(&Path) -> Result<String, String>,
    flavour: Flavour,
    files: Vec<File>,
    index: HashMap<String, usize>,
    bytes: u64,
    reads: usize,
    skipped: Vec<Skipped>,
    /// The stylesheets, in the order they are imported or written.
    css: Vec<Css>,
    /// The component files whose `<style>` blocks have been taken.
    styled: BTreeSet<usize>,
    /// Whether each `.vue` or `.svelte` file holds code of its own, once known (so a component used many times
    /// is looked at once).
    holds_code: HashMap<usize, bool>,
    /// Eleventy: what `.html` files are written in.
    html_dialect: Dialect,
    /// Eleventy and Jekyll: the files found to be pages.
    site_pages: BTreeSet<String>,
    /// Zola: the Markdown text of each page that has some and is plain (#185c2), by page name: its template's
    /// `{{ page.content | safe }}` is that text.
    zola_markdown: HashMap<String, String>,
    /// Hugo: the files read as layouts (the base template and the partials it draws), where a partial is followed.
    layout_files: BTreeSet<usize>,
    /// The folder pages are found in (Hugo's `content`, askama's templates folder; Eleventy's and Jekyll's is the
    /// top), and the one includes are named from (askama).
    root: String,
    /// Hugo: the language its config names.
    lang: Option<String>,
    /// The title and language an Astro page's layout gave it, by the page's file.
    page_shell: HashMap<String, (Option<String>, Option<String>)>,
    /// While an Astro page is expanded: the page's file and the layout its tag names, which is followed.
    active_layout: Option<(usize, usize)>,
    report: Report,
}

/// What lies at a path of the project.
enum Stat {
    File(u64),
    Folder,
    Link,
    Other,
}

fn read_project(
    dir: &Path,
    read_file: &mut dyn FnMut(&Path) -> Result<String, String>,
    flavour: Flavour,
    others: &[Flavour],
    name: Option<String>,
) -> Result<Opened, FolderError> {
    fs::read_dir(dir).map_err(|e| FolderError::Unlisted(e.to_string()))?;
    let root = match flavour {
        Flavour::Hugo => "content".to_owned(),
        Flavour::Askama => askama_dirs(dir, read_file).dir,
        Flavour::Zola => "templates".to_owned(),
        _ => String::new(),
    };
    let mut project = Project {
        dir: dir.to_owned(),
        read: read_file,
        flavour,
        files: Vec::new(),
        index: HashMap::new(),
        bytes: 0,
        reads: 0,
        skipped: Vec::new(),
        css: Vec::new(),
        styled: BTreeSet::new(),
        holds_code: HashMap::new(),
        html_dialect: Dialect::Liquid,
        site_pages: BTreeSet::new(),
        zola_markdown: HashMap::new(),
        layout_files: BTreeSet::new(),
        root,
        lang: None,
        page_shell: HashMap::new(),
        active_layout: None,
        report: Report::default(),
    };
    if flavour.is_site() {
        return read_site(project, others, name);
    }
    let mut pages = project.page_files();
    if pages.is_empty() {
        // Vite's starter has no pages folder: `src/App` is the home page.
        match project.app_file() {
            Some(rel) => pages.push((rel, "index".to_owned())),
            None => return Err(FolderError::NoProjectPages),
        }
    }
    if !others.is_empty() {
        let names: Vec<&str> = others.iter().map(|f| f.name()).collect();
        project.report.add(
            "package.json",
            &[],
            format!("the other frameworks the project uses ({})", names.join(", ")),
            format!("only {} source is read; the components of the others are kept as code", flavour.name()),
        );
    }
    let mut islands: Vec<Island> = Vec::new();
    let mut inputs: Vec<(String, String, Tree, Option<PageCode>)> = Vec::new();
    let mut slugs = BTreeSet::new();
    for (rel, slug) in pages {
        if !slugs.insert(slug.clone()) {
            project.report.add(&rel, &[], format!("the file {rel:?}"), format!("another file is already the page {slug:?}"));
            continue;
        }
        if let Some((tree, code)) = project.page(&rel, &mut islands) {
            inputs.push((slug, rel, tree, code));
        }
    }
    // The stylesheets pages and components import, then those the pages' shells link; `title` and `lang`
    // are the shells' too.
    let mut shells: HashMap<String, (Option<String>, Option<String>)> = HashMap::new();
    for (slug, file, ..) in &inputs {
        if let Some(shell) = project.page_shell.remove(file) {
            // An Astro page's layout is its shell.
            shells.insert(slug.clone(), shell);
            continue;
        }
        if project.flavour == Flavour::Astro {
            continue;
        }
        let shell = format!("{slug}.html");
        if let Some(text) = project.read_text(&shell) {
            let (title, lang, links) = shell_of(&parse(&text, Limits::default()));
            for href in links {
                if let Some(rel) = join_rel("", href.trim_start_matches('/')).filter(|_| !href.contains(':') && !href.starts_with("//")) {
                    project.add_css(rel);
                }
            }
            shells.insert(slug.clone(), (title, lang));
        }
    }
    finish(project, inputs, shells, &islands, name)
}

/// The site made of the pages read (`slug`, file, tree, code) and the shells (title, language) they were given:
/// the stylesheets the pages and components import and the shells link, in that order, then the assembly.
fn finish(
    mut project: Project<'_>,
    inputs: Vec<(String, String, Tree, Option<PageCode>)>,
    shells: HashMap<String, (Option<String>, Option<String>)>,
    islands: &[Island],
    name: Option<String>,
) -> Result<Opened, FolderError> {
    let mut css = String::new();
    let sheets = std::mem::take(&mut project.css);
    for sheet in &sheets {
        let text = match sheet {
            Css::File(rel) => project.read_text(rel),
            Css::Text(text) => Some(text.clone()),
        };
        if let Some(text) = text {
            css.push_str(&text);
            css.push('\n');
        }
    }
    let Project { mut report, skipped, .. } = project;
    let sheet = sheet::prepare(&css, &mut report, false);
    let inputs: Vec<Input> = inputs
        .into_iter()
        .map(|(slug, file, mut tree, code)| {
            if let Some((title, lang)) = shells.get(&slug) {
                shell_into(&mut tree, title.as_deref(), lang.as_deref());
            }
            Input { slug, file, tree, code, html_sources: Vec::new(), plain_html: false }
        })
        .collect();
    let (site, report) = assemble(sheet, report, inputs, islands, name);
    Ok((site, report, skipped))
}

/// The title, the language and the stylesheets a shell page (`index.html`) names.
fn shell_of(tree: &Tree) -> (Option<String>, Option<String>, Vec<String>) {
    let (mut title, mut lang, mut links) = (None, None, Vec::new());
    for el in tree.elements() {
        match el.name.as_str() {
            "html" if lang.is_none() => lang = el.attr("lang").map(str::to_owned),
            "title" if title.is_none() => {
                title = Some(el.children.iter().filter_map(|n| if let Node::Text(t) = n { Some(t.as_str()) } else { None }).collect::<String>());
            }
            "link" if el.attr("rel").is_some_and(|r| r.split_ascii_whitespace().any(|t| t.eq_ignore_ascii_case("stylesheet"))) => {
                if let Some(href) = el.attr("href") {
                    links.push(href.to_owned());
                }
            }
            _ => {}
        }
    }
    (title, lang, links)
}

/// Puts the shell's title and language into a page's tree, which is `html > (head > title, body)`.
fn shell_into(tree: &mut Tree, title: Option<&str>, lang: Option<&str>) {
    if let Some(Node::Element(html)) = tree.children.first_mut() {
        if let Some(lang) = lang {
            html.attrs.push(("lang".to_owned(), lang.to_owned()));
        }
        if let Some(title) = title {
            let title = Element { name: "title".to_owned(), attrs: Vec::new(), children: vec![Node::Text(title.to_owned())] };
            let head = Element { name: "head".to_owned(), attrs: Vec::new(), children: vec![Node::Element(title)] };
            html.children.insert(0, Node::Element(head));
        }
    }
}

/// `a/b` and `../c` joined to `c` under the project's root, or `None` when it leaves the project or names
/// something never read (`node_modules`, a name that starts with a dot).
fn join_rel(from_dir: &str, spec: &str) -> Option<String> {
    let mut parts: Vec<&str> = from_dir.split('/').filter(|p| !p.is_empty()).collect();
    for part in spec.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            p if p == "node_modules" || p.starts_with('.') || p.contains('\\') => return None,
            p => parts.push(p),
        }
    }
    (!parts.is_empty()).then(|| parts.join("/"))
}

/// The folder part of a path of the project.
fn parent(rel: &str) -> &str {
    rel.rsplit_once('/').map_or("", |(dir, _)| dir)
}

/// `CamelCase` and `snake_case` as `camel-case` and `snake-case`: the page names WebCraft writes
/// (`BlogPost`) read as the names it takes (`blog-post`).
pub(crate) fn kebab(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut prev_lower = false;
    for c in name.chars() {
        if c.is_ascii_uppercase() && prev_lower {
            out.push('-');
        }
        out.push(if c == '_' { '-' } else { c.to_ascii_lowercase() });
        prev_lower = c.is_ascii_lowercase() || c.is_ascii_digit();
    }
    out
}

fn is_source(flavour: Flavour, name: &str) -> bool {
    flavour.extensions().iter().any(|e| name.ends_with(e))
}

/// What an Astro page file that isn't a component is, for the report: a Markdown, MDX or HTML page, or a
/// script that is an endpoint.
fn astro_other(name: &str) -> Option<&'static str> {
    let ext = name.rsplit_once('.').map(|(_, e)| e)?;
    match ext {
        "md" => Some("a Markdown page"),
        "mdx" => Some("an MDX page"),
        "html" => Some("an HTML page"),
        "js" | "ts" => Some("an endpoint"),
        _ => None,
    }
}

/// The route of the file `rel_in_root` of a pages folder (`app` when `app_style`): its page name, whether
/// that joined parts of the path, or why it is no page.
enum Route {
    Page {
        slug: String,
        joined: bool,
    },
    Dynamic,
    /// SvelteKit's `+layout.svelte`, which isn't read yet.
    Layout,
    NotAPage,
}

fn route(rel_in_root: &str, style: Style) -> Route {
    let mut parts: Vec<&str> = rel_in_root.split('/').collect();
    let Some(file) = parts.pop() else { return Route::NotAPage };
    let stem = file.rsplit_once('.').map_or(file, |(s, _)| s);
    let app_style = !matches!(style, Style::Files | Style::Astro | Style::Site);
    if app_style {
        if style == Style::Kit && stem == "+layout" {
            return Route::Layout;
        }
        if stem != if style == Style::Kit { "+page" } else { "page" } {
            return Route::NotAPage;
        }
        parts.retain(|p| !(p.starts_with('(') && p.ends_with(')')));
    } else {
        // Next's own files, and its API routes, are no pages; Astro leaves out what starts with `_`, in any part
        // of the path.
        if (style != Style::Site && stem.starts_with('_')) || (style == Style::Files && parts.first() == Some(&"api")) {
            return Route::NotAPage;
        }
        if style == Style::Astro && parts.iter().any(|p| p.starts_with('_')) {
            return Route::NotAPage;
        }
        parts.push(stem);
    }
    if parts.iter().any(|p| p.starts_with('[') || p.starts_with("(...")) {
        return Route::Dynamic;
    }
    let mut names: Vec<String> = parts.iter().map(|p| kebab(p)).collect();
    if !app_style && names.last().is_some_and(|n| n == "index") {
        names.pop();
    }
    let joined = names.len() > 1;
    let slug = if names.is_empty() { "index".to_owned() } else { names.join("-") };
    Route::Page { slug, joined }
}

impl Project<'_> {
    fn stat(&self, rel: &str) -> Option<Stat> {
        let mut path = self.dir.clone();
        let parts: Vec<&str> = rel.split('/').collect();
        let last = parts.len().saturating_sub(1);
        for (i, part) in parts.iter().enumerate() {
            path.push(part);
            let meta = fs::symlink_metadata(&path).ok()?;
            if meta.file_type().is_symlink() {
                return Some(Stat::Link);
            }
            if i < last {
                if !meta.is_dir() {
                    return None;
                }
            } else {
                return Some(if meta.is_file() {
                    Stat::File(meta.len())
                } else if meta.is_dir() {
                    Stat::Folder
                } else {
                    Stat::Other
                });
            }
        }
        None
    }

    fn skip(&mut self, name: &str, why: Skip) {
        self.skipped.push(Skipped { name: name.to_owned(), why });
    }

    /// The text of a file of the project, within the limits; `None` when there is no such file or it isn't read
    /// (and the reason is in `skipped`).
    fn read_text(&mut self, rel: &str) -> Option<String> {
        let len = match self.stat(rel)? {
            Stat::File(len) => len,
            Stat::Link => {
                self.skip(rel, Skip::SymbolicLink);
                return None;
            }
            Stat::Folder | Stat::Other => return None,
        };
        if self.reads >= crate::limits::project_files() {
            self.skip(rel, Skip::TooManyFiles);
            return None;
        }
        if len > crate::limits::project_file_bytes() {
            self.skip(rel, Skip::FileTooBig);
            return None;
        }
        if self.bytes.saturating_add(len) > crate::limits::folder_bytes() {
            self.skip(rel, Skip::TooBig);
            return None;
        }
        let path = self.dir.join(rel);
        match (self.read)(&path) {
            Ok(text) => {
                self.reads = self.reads.saturating_add(1);
                self.bytes = self.bytes.saturating_add(u64::try_from(text.len()).unwrap_or(u64::MAX));
                Some(text)
            }
            Err(why) => {
                self.skip(rel, Skip::Unreadable(why));
                None
            }
        }
    }

    fn add_css(&mut self, rel: String) {
        if !self.css.iter().any(|c| matches!(c, Css::File(r) if *r == rel)) {
            self.css.push(Css::File(rel));
        }
    }

    /// The home page of a project with no pages folder: Vite's `src/App`.
    fn app_file(&mut self) -> Option<String> {
        // Astro has no `App`: a project with no page has none.
        if self.flavour == Flavour::Astro {
            return None;
        }
        let exts: &[&str] = if self.flavour.dialect().is_some() { self.flavour.extensions() } else { &[".tsx", ".jsx"] };
        exts.iter().map(|ext| format!("src/App{ext}")).find(|rel| matches!(self.stat(rel), Some(Stat::File(_))))
    }

    /// The page files, with their page names, in the order of their paths: what `src/pages`, `pages` and
    /// `app` hold. A dynamic route, and a path that names several parts, are reported.
    fn page_files(&mut self) -> Vec<(String, String)> {
        let mut found: Vec<(String, String)> = Vec::new();
        // Names looked at in all the page folders together, so that a tree of many folders of many names is
        // not walked to its end.
        let mut looked = 0usize;
        for &(root, style) in self.flavour.roots() {
            let mut folders = vec![root.to_owned()];
            let mut count = 0usize;
            while let Some(folder) = folders.pop() {
                if looked >= crate::limits::project_entries() {
                    self.skip(&folder, Skip::TooManyFiles);
                    continue;
                }
                match self.stat(&folder) {
                    Some(Stat::Folder) => {}
                    Some(Stat::Link) => {
                        self.skip(&folder, Skip::SymbolicLink);
                        continue;
                    }
                    _ => continue,
                }
                let Ok(entries) = fs::read_dir(self.dir.join(&folder)) else { continue };
                // A folder of millions of names is no project: only the first ones are looked at.
                let room = crate::limits::project_files().min(crate::limits::project_entries().saturating_sub(looked));
                let mut names: Vec<String> = entries.flatten().take(room).map(|e| e.file_name().to_string_lossy().into_owned()).collect();
                looked = looked.saturating_add(names.len());
                names.sort();
                for name in names {
                    if name == "node_modules" || name.starts_with('.') {
                        continue;
                    }
                    let rel = format!("{folder}/{name}");
                    let in_root = rel.strip_prefix(root).map_or("", |r| r.trim_start_matches('/')).to_owned();
                    let in_root = in_root.as_str();
                    match self.stat(&rel) {
                        Some(Stat::Folder) => folders.push(rel),
                        Some(Stat::Link) => self.skip(&rel, Skip::SymbolicLink),
                        Some(Stat::File(_)) if self.flavour == Flavour::Astro && !is_source(self.flavour, &name) && astro_other(&name).is_some() => {
                            // Pages and endpoints of Astro that aren't components: said, not read.
                            let kind = astro_other(&name).unwrap_or("a file");
                            match route(in_root, style) {
                                Route::Page { .. } => self.report.add(
                                    &rel,
                                    &[],
                                    format!("the file {rel:?}"),
                                    format!("{kind} isn't read as a page of the site; it was skipped"),
                                ),
                                Route::Dynamic => self.report.add(
                                    &rel,
                                    &[],
                                    format!("the file {rel:?}"),
                                    "a dynamic route stands for many pages, so it is not a page; it was skipped".to_owned(),
                                ),
                                Route::NotAPage | Route::Layout => {}
                            }
                        }
                        Some(Stat::File(_)) if is_source(self.flavour, &name) => match route(in_root, style) {
                            Route::NotAPage => {}
                            Route::Layout => self.report.add_once(
                                root,
                                "+layout".to_owned(),
                                &[],
                                "the layout files (+layout.svelte)".to_owned(),
                                "layouts aren't read yet; each page is read without its layout".to_owned(),
                            ),
                            Route::Dynamic => self.report.add(
                                &rel,
                                &[],
                                format!("the file {rel:?}"),
                                "a dynamic route stands for many pages, so it is not a page; it was skipped".to_owned(),
                            ),
                            Route::Page { slug, .. } if !valid_slug(&slug) => self.report.add(
                                &rel,
                                &[],
                                format!("the file {rel:?}"),
                                format!("{slug:?} isn't a page name (a-z, 0-9 and -); it was skipped"),
                            ),
                            Route::Page { slug, joined } => {
                                count = count.saturating_add(1);
                                if count > crate::limits::folder_pages() {
                                    self.skip(&rel, Skip::TooManyPages);
                                    continue;
                                }
                                if joined {
                                    self.report.add(
                                        &rel,
                                        &[],
                                        format!("the route of {rel:?}"),
                                        format!("a page name has no parts, so the route was flattened to {slug:?}"),
                                    );
                                }
                                found.push((rel, slug));
                            }
                        },
                        _ => {}
                    }
                }
            }
        }
        found.sort();
        found
    }

    /// Reads and parses `rel` once; its place in `files`.
    fn load(&mut self, rel: &str) -> Option<usize> {
        if let Some(i) = self.index.get(rel) {
            return Some(*i);
        }
        let text = self.read_text(rel)?;
        let tsx = rel.ends_with(".tsx");
        let dialect = if self.flavour.is_site() {
            Some(self.site_dialect(rel, &text)?)
        } else {
            self.flavour.dialect().filter(|_| is_source(self.flavour, rel))
        };
        let (mut parsed, mut sfc, mut error) = (None, None, None);
        match dialect {
            Some(dialect) => match template::read(&text, dialect) {
                Ok(read) => sfc = Some(Rc::new(read)),
                Err(why) => error = Some(why),
            },
            None => match jsx::parse(&text, tsx) {
                Ok(read) => parsed = Some(read),
                Err(why) => error = Some(why),
            },
        }
        let id = self.files.len();
        self.index.insert(rel.to_owned(), id);
        if let Some(sfc) = &sfc {
            for (what, why) in &sfc.notes {
                self.report.add(rel, &[], what.clone(), why.clone());
            }
        }
        // Stylesheets a file imports are read after the pages, in the order the files were read.
        let imports: Vec<&jsx::Import> = match (&parsed, &sfc) {
            (Some(p), _) => p.imports.iter().collect(),
            (None, Some(sfc)) => sfc.imports().collect(),
            (None, None) => Vec::new(),
        };
        {
            let imported: Vec<String> =
                imports.iter().filter(|i| i.bindings.is_empty() && i.spec.ends_with(".css")).map(|i| i.spec.clone()).collect();
            for spec in imported {
                match join_rel(parent(rel), &spec).filter(|_| spec.starts_with('.')) {
                    Some(css) => self.add_css(css),
                    None => self.report.add_once(
                        rel,
                        spec.clone(),
                        &[],
                        format!("the stylesheet {spec:?}"),
                        "only stylesheets inside the project are read".to_owned(),
                    ),
                }
            }
        }
        self.files.push(File { rel: rel.to_owned(), tsx, parsed, sfc, error });
        Some(id)
    }

    /// The file a relative import names, trying the extensions a bundler tries.
    fn resolve(&self, from: &str, spec: &str) -> Option<String> {
        if !spec.starts_with('.') {
            return None;
        }
        let base = join_rel(parent(from), spec)?;
        let mut candidates = Vec::new();
        if is_source(self.flavour, &base) {
            candidates.push(base.clone());
        }
        let exts: Vec<&str> = self.flavour.extensions().iter().map(|e| e.trim_start_matches('.')).collect();
        for ext in &exts {
            candidates.push(format!("{base}.{ext}"));
        }
        for ext in &exts {
            candidates.push(format!("{base}/index.{ext}"));
        }
        candidates.into_iter().find(|c| matches!(self.stat(c), Some(Stat::File(_) | Stat::Link)))
    }

    fn syntax_of(&self, file: usize) -> IslandSyntax {
        if self.flavour.is_site() {
            let dialect = self.files.get(file).and_then(|f| f.sfc.as_ref()).map(|s| s.dialect);
            return match dialect {
                Some(Dialect::Nunjucks) => IslandSyntax::Nunjucks,
                Some(Dialect::GoTemplate) => IslandSyntax::GoTemplate,
                Some(Dialect::Jinja) => IslandSyntax::Jinja,
                _ => match self.flavour {
                    Flavour::Hugo => IslandSyntax::GoTemplate,
                    Flavour::Askama | Flavour::Zola => IslandSyntax::Jinja,
                    _ => IslandSyntax::Liquid,
                },
            };
        }
        let tsx = self.files.get(file).is_some_and(|f| f.tsx);
        match (self.flavour, tsx) {
            (Flavour::Vue, _) => IslandSyntax::Vue,
            (Flavour::Svelte, _) => IslandSyntax::Svelte,
            (Flavour::Astro, _) => IslandSyntax::Astro,
            (Flavour::Eleventy | Flavour::Jekyll, _) => IslandSyntax::Liquid,
            (Flavour::Hugo, _) => IslandSyntax::GoTemplate,
            (Flavour::Askama | Flavour::Zola, _) => IslandSyntax::Jinja,
            (Flavour::React, false) => IslandSyntax::Jsx,
            (Flavour::React, true) => IslandSyntax::Tsx,
            (Flavour::Solid, false) => IslandSyntax::SolidJsx,
            (Flavour::Solid, true) => IslandSyntax::SolidTsx,
        }
    }

    /// One page file as a tree and the code around its markup; `None` (and a line in the report) when it is
    /// no page.
    fn page(&mut self, rel: &str, islands: &mut Vec<Island>) -> Option<(Tree, Option<PageCode>)> {
        let id = self.load(rel)?;
        let file = self.files.get(id)?;
        if let Some(sfc) = file.sfc.clone() {
            return self.page_sfc(rel, id, &sfc, islands);
        }
        let Some(parsed) = file.parsed.clone() else {
            let why = file.error.clone().unwrap_or_default();
            let what = if self.flavour.dialect().is_some() { "a component" } else { "JSX" };
            self.report.add(rel, &[], format!("the file {rel:?}"), format!("it can't be read as {what} ({why}); it was skipped"));
            return None;
        };
        let Some(func) = parsed.export("default") else {
            self.report.add(
                rel,
                &[],
                format!("the file {rel:?}"),
                "it has no default export that is a function, so it is no page; it was skipped".to_owned(),
            );
            return None;
        };
        let syntax = self.syntax_of(id);
        let page_ctx = Rc::new(Ctx { file: id, slot: None });
        let run = |project: &mut Project<'_>, items: Vec<Jx>, islands: &mut Vec<Island>| {
            let mut st = State::new(islands);
            let nodes = jsx::expand(project, &mut st, items, Rc::clone(&page_ctx), &page_ctx, 0, &mut Vec::new(), 1).unwrap_or_default();
            (nodes, st.notes, st.truncated, st.followed)
        };
        let (items, region, forced_code) = match &func.returned {
            Returned::None => {
                self.report.add(rel, &[], format!("the file {rel:?}"), "it returns no JSX, so it is no page; it was skipped".to_owned());
                return None;
            }
            Returned::Many { last } => {
                let span = (*last)?;
                (vec![Jx::Island { span, expr: false }], span, true)
            }
            Returned::One { root, span, .. } => (vec![root.clone()], *span, false),
        };
        let before = islands.len();
        let (mut nodes, mut notes, mut truncated, mut followed) = run(self, items, islands);
        let mut region = region;
        let mut has_code = forced_code || parsed.other_code || func.extra || !imports_are_followed(&parsed, &followed);
        // A wrapper (a fragment, or a `div` with no attribute) stays in the code when there is code; the
        // markup is what it holds, so that export puts it back inside.
        if has_code && let Returned::One { root, inner: Some(inner), .. } = &func.returned {
            let text = &parsed.text;
            let inner_text = slice(text, *inner);
            let start = inner.0.saturating_add(inner_text.len().saturating_sub(inner_text.trim_start().len()));
            let end = inner.1.saturating_sub(inner_text.len().saturating_sub(inner_text.trim_end().len()));
            let kids = match root {
                Jx::El { kids, .. } | Jx::Frag(kids) => Some(kids.clone()),
                _ => None,
            };
            if start < end
                && let Some(kids) = kids
            {
                islands.truncate(before);
                (nodes, notes, truncated, followed) = run(self, kids, islands);
                region = (start, end);
                has_code = forced_code || parsed.other_code || func.extra || !imports_are_followed(&parsed, &followed);
            }
        }
        for (what, why) in notes {
            self.report.add(rel, &[], what, why);
        }
        // The code keeps every import but those of the components that were followed (their markup is in the
        // page now) and of stylesheets (the site's stylesheet is written and linked as it is).
        let dropped: Vec<jsx::Span> = parsed.imports.iter().filter(|i| import_is_followed(i, &followed)).map(|i| i.span).collect();
        let code = has_code.then(|| PageCode { syntax, source: with_marker(&parsed.text, region, syntax.marker(), &dropped) });
        let body = Element { name: "body".to_owned(), attrs: Vec::new(), children: nodes };
        let html = Element { name: "html".to_owned(), attrs: Vec::new(), children: vec![Node::Element(body)] };
        Some((Tree { children: vec![Node::Element(html)], truncated }, code))
    }
}

/// A page's expansion: its nodes, what couldn't be kept, whether a limit stopped the tree, and the names (in
/// the page's file) of the components that were followed.
type Expanded = (Vec<Node>, Vec<(String, String)>, bool, BTreeSet<String>);

impl Project<'_> {
    /// `items` expanded as the page file `ctx` reads them: the nodes, what couldn't be kept, whether a limit
    /// stopped the tree, and the names (in the page's file) of the components that were followed.
    fn expand_page(&mut self, items: Vec<Jx>, islands: &mut Vec<Island>, ctx: &Rc<Ctx>) -> Expanded {
        let mut st = State::new(islands);
        let nodes = jsx::expand(self, &mut st, items, Rc::clone(ctx), ctx, 0, &mut Vec::new(), 1).unwrap_or_default();
        (nodes, st.notes, st.truncated, st.followed)
    }

    /// A `.vue`, `.svelte` or `.astro` page as a tree and the code around its markup.
    fn page_sfc(&mut self, rel: &str, id: usize, sfc: &Sfc, islands: &mut Vec<Island>) -> Option<(Tree, Option<PageCode>)> {
        if sfc.is_document() {
            self.report.add(
                rel,
                &[],
                format!("the file {rel:?}"),
                "its markup is a whole document, which is read only as a layout; it was skipped".to_owned(),
            );
            return None;
        }
        let syntax = self.syntax_of(id);
        let page_ctx = Rc::new(Ctx { file: id, slot: None });
        let before = islands.len();
        // An Astro page that is one layout's tag is read as the layout's markup around the tag's children.
        let layout = match self.page_layout(id, sfc) {
            Ok(layout) => Some(layout),
            Err(why) => {
                if let Some(why) = why {
                    self.report.add(rel, &[], "its layout".to_owned(), format!("it wasn't followed, so the page stays code: {why}"));
                }
                None
            }
        };
        let items = layout.as_ref().map_or_else(|| sfc.nodes.clone(), |l| l.items.clone());
        self.active_layout = layout.as_ref().map(|l| (id, l.file));
        let (mut nodes, mut notes, mut truncated, mut followed) = self.expand_page(items, islands, &page_ctx);
        self.active_layout = None;
        if let Some(l) = &layout
            && !followed.contains(&l.local)
        {
            self.report.add(
                rel,
                &[],
                "its layout".to_owned(),
                "it wasn't followed, so the page stays code: its markup holds something that can't be drawn".to_owned(),
            );
        }
        let layout = layout.filter(|l| followed.contains(&l.local));
        let plan_of = |followed: &BTreeSet<String>, mine: &[Island]| {
            sfc.plan(&|i| import_is_followed(i, followed), &|k| sfc.styles.get(k).is_some_and(|s| s.readable), false, &|name| {
                layout.as_ref().is_some_and(|l| l.consts.contains(name) && only_a_prop(sfc, mine, name))
            })
        };
        let mut plan = plan_of(&followed, islands.get(before..).unwrap_or(&[]));
        let mut region = sfc.region;
        // A wrapper (a `div` with no attribute) stays in the code when there is code; the markup is what it
        // holds, so that export puts it back inside.
        if plan.code
            && let Some(inner) = sfc.lone
            && let [Jx::El { kids, .. }] = sfc.nodes.as_slice()
        {
            let inner = template::trimmed(&sfc.text, inner);
            if inner.0 < inner.1 {
                islands.truncate(before);
                (nodes, notes, truncated, followed) = self.expand_page(kids.clone(), islands, &page_ctx);
                region = inner;
                plan = plan_of(&followed, islands.get(before..).unwrap_or(&[]));
            }
        }
        // An Astro page with code that is one layout's tag: the code is the front matter and the tag's children,
        // the marker where the page's markup is. The tag itself is no code; export writes it (`docs/design.md` §12.5).
        let mut tag_spans: Vec<jsx::Span> = Vec::new();
        if plan.code
            && let Some(l) = &layout
            && let Some((open, close)) = sfc.root_tag
            && let [Jx::Use { local, kids, span, .. }] = l.items.as_slice()
        {
            let mut inner = template::trimmed(&sfc.text, (open.1, close.0));
            let mut kids = kids.clone();
            // The lone `div` rule, inside the tag's children.
            if let [Jx::El { name, attrs, kids: inside, span: div }] = kids.as_slice()
                && name == "div"
                && attrs.is_empty()
                && let Some(within) = Self::plain_div_inner(&sfc.text, *div)
            {
                let within = template::trimmed(&sfc.text, within);
                if within.0 < within.1 {
                    inner = within;
                    kids = inside.clone();
                }
            }
            islands.truncate(before);
            let items = vec![Jx::Use { local: local.clone(), plain: true, kids, span: *span, expr: false }];
            self.active_layout = Some((id, l.file));
            (nodes, notes, truncated, followed) = self.expand_page(items, islands, &page_ctx);
            self.active_layout = None;
            region = inner;
            plan = plan_of(&followed, islands.get(before..).unwrap_or(&[]));
            tag_spans = vec![(sfc.line_start(open.0), open.1), (sfc.line_start(close.0), close.1)];
        }
        if let Some(l) = &layout {
            // The layout's own name is no name of what it drew around the page's content.
            if let [Node::Element(only)] = nodes.as_mut_slice() {
                let named = kebab(&l.local);
                only.attrs.retain(|(k, v)| !(k == NAME_ATTR && *v == named));
            }
            self.page_shell.insert(rel.to_owned(), (l.title.clone(), l.lang.clone()));
            for href in &l.links {
                if let Some(css) = join_rel("public", href.trim_start_matches('/')).filter(|_| !href.contains(':') && !href.starts_with("//")) {
                    self.add_css(css);
                }
            }
        }
        for (what, why) in notes {
            self.report.add(rel, &[], what, why);
        }
        self.take_styles(rel, sfc);
        let Plan { mut dropped, code } = plan;
        dropped.extend(tag_spans);
        dropped.sort_unstable();
        let code = code.then(|| PageCode { syntax, source: with_marker(&sfc.text, region, syntax.marker(), &dropped) });
        let body = Element { name: "body".to_owned(), attrs: Vec::new(), children: nodes };
        let html = Element { name: "html".to_owned(), attrs: Vec::new(), children: vec![Node::Element(body)] };
        Some((Tree { children: vec![Node::Element(html)], truncated }, code))
    }

    /// What a `div` with no attribute holds, given where it is in `text`: between its opening tag's `>` and the
    /// start of its closing tag. `None` when the text doesn't end with a closing `</div>`.
    fn plain_div_inner(text: &str, div: jsx::Span) -> Option<jsx::Span> {
        let whole = text.get(div.0..div.1)?;
        let open_end = div.0.checked_add(whole.find('>')?)?.checked_add(1)?;
        let close = div.1.checked_sub("</div>".len())?;
        let tail = text.get(close..div.1)?;
        (tail.eq_ignore_ascii_case("</div>") && open_end <= close).then_some((open_end, close))
    }

    /// The component file `local` names in the file `from`, when it is imported from a relative path inside
    /// the project and the file is read; with the name it imports (`None` for the default export).
    fn component_file(&mut self, from: usize, local: &str) -> Option<(usize, Option<String>)> {
        let (spec, imported) = {
            let file = self.files.get(from)?;
            let imports: Vec<&jsx::Import> = match (&file.parsed, &file.sfc) {
                (Some(p), _) => p.imports.iter().collect(),
                (None, Some(sfc)) => sfc.imports().collect(),
                (None, None) => return None,
            };
            imports.iter().find_map(|i| i.bindings.iter().find(|b| b.local == local).map(|b| (i.spec.clone(), b.imported.clone())))?
        };
        let from_rel = self.files.get(from)?.rel.clone();
        let rel = self.resolve(&from_rel, &spec)?;
        Some((self.load(&rel)?, imported))
    }

    /// The layout an Astro page is the tag of, when it can be followed without losing anything: the page is
    /// that one tag; the layout is a document that holds only the code `Sfc::layout` allows, its own code
    /// is nothing but imports of components and styles that can be read and the props it takes; and what the
    /// tag gives it is text, or the name of a `const` of the page that is text.
    ///
    /// `Err(None)` when the page is no layout's tag; `Err(Some(why))` when it is, and the layout can't be followed.
    fn page_layout(&mut self, id: usize, sfc: &Sfc) -> Result<PageLayout, Option<String>> {
        if self.flavour != Flavour::Astro {
            return Err(None);
        }
        // A layout's tag with an attribute that is code (a directive, a spread) is read as one piece of code.
        if let [Jx::Island { span, .. }] = sfc.nodes.as_slice()
            && let Some(tag) = sfc.text.get(span.0..span.1).and_then(|t| t.strip_prefix('<'))
        {
            let name: String = tag.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
            if name.starts_with(|c: char| c.is_ascii_uppercase())
                && let Some((file, None)) = self.component_file(id, &name)
                && self.files.get(file).and_then(|f| f.sfc.as_ref()).is_some_and(|s| s.is_document())
            {
                return Err(Some("the tag gives it an attribute that is code (a directive or a spread)".to_owned()));
            }
        }
        let props = sfc.root_props.as_ref().ok_or(None)?;
        let [Jx::Use { local, kids, span, .. }] = sfc.nodes.as_slice() else { return Err(None) };
        let (file, imported) = self.component_file(id, local).ok_or(None)?;
        if imported.is_some() {
            return Err(None);
        }
        let layout_sfc = self.files.get(file).and_then(|f| f.sfc.as_ref()).ok_or(None)?;
        if !layout_sfc.is_document() {
            return Err(None);
        }
        if layout_sfc.takes().is_empty() && layout_sfc.text.contains("Astro.props") {
            return Err(Some(
                "it takes its props in a way that isn't read (a default, a type or a computed value), which is code of its own".to_owned(),
            ));
        }
        let layout = layout_sfc.layout_why().map_err(Some)?;
        match count_slots(&layout.body) {
            0 => return Err(Some("it has no `<slot />` for the page's content".to_owned())),
            1 => {}
            n => return Err(Some(format!("it has {n} places for the page's content, not one `<slot />`"))),
        }
        if layout_sfc.mentions_a_prop(&layout.body, &layout_sfc.takes()) {
            return Err(Some("a prop it takes stands somewhere other than alone in its <title>".to_owned()));
        }
        let flavour = self.flavour;
        let code =
            layout_sfc.plan(&|i| component_import(flavour, i), &|k| layout_sfc.styles.get(k).is_some_and(|s| s.readable), true, &|_| false).code;
        if code {
            return Err(Some("it holds code of its own".to_owned()));
        }
        let consts: Vec<&ConstDecl> = sfc.scripts.iter().flat_map(|s| s.consts.iter()).collect();
        let mut title = None;
        let mut used = BTreeSet::new();
        for prop in props {
            let value = match &prop.value {
                PropValue::Text(text) => text.clone(),
                PropValue::Ident(name) => {
                    let Some(decl) = consts.iter().find(|c| c.name == *name) else {
                        return Err(Some(format!("the tag gives `{}` the value `{{{name}}}`, which isn't text the page sets", prop.name)));
                    };
                    used.insert(name.clone());
                    decl.value.clone()
                }
                PropValue::Other if prop.name.contains(':') => {
                    return Err(Some(format!("the tag gives it `{}`, which is code", prop.name)));
                }
                PropValue::Other => return Err(Some(format!("the tag gives `{}` a value that isn't text, which is code", prop.name))),
            };
            if !layout.takes.contains(&prop.name) {
                return Err(Some(format!("the tag gives it `{}`, a prop it doesn't take", prop.name)));
            }
            if matches!(&layout.title, Title::Prop(p) if *p == prop.name) {
                title = Some(value);
            }
        }
        let title = match layout.title {
            Title::Text(text) => Some(text),
            Title::Prop(_) => title,
            Title::None => None,
        };
        Ok(PageLayout {
            file,
            local: local.clone(),
            items: vec![Jx::Use { local: local.clone(), plain: true, kids: kids.clone(), span: *span, expr: false }],
            consts: used,
            title,
            lang: layout.lang,
            links: layout.links,
        })
    }

    /// Adds the rules of the file's `<style>` blocks that are plain CSS to the stylesheet, after the CSS the
    /// file imports, and says what applies more widely than it did and what wasn't read.
    fn take_styles(&mut self, rel: &str, sfc: &Sfc) {
        for style in &sfc.styles {
            if style.readable {
                self.css.push(Css::Text(slice(&sfc.text, style.content).to_owned()));
                if style.scoped {
                    self.report.add_once(
                        rel,
                        "scoped".to_owned(),
                        &[],
                        format!("the scope of the styles of {rel:?}"),
                        "its styles now apply to the whole site".to_owned(),
                    );
                }
            } else if let Some(why) = &style.why_not {
                self.report.add(rel, &[], format!("a <style> block of {rel:?}"), format!("{why}, so it is not read"));
            }
        }
    }
}

/// The layout an Astro page is the tag of, and what it gives the page.
struct PageLayout {
    /// The layout's file.
    file: usize,
    /// The name the page's file gives it.
    local: String,
    /// What is expanded in place of the page's markup: the layout's tag, as a component with no props, around the
    /// tag's children.
    items: Vec<Jx>,
    /// The `const`s of the page that the tag gives the layout as props.
    consts: BTreeSet<String>,
    title: Option<String>,
    lang: Option<String>,
    /// The stylesheets the layout's head links.
    links: Vec<String>,
}

/// Whether `name`, a `const` of an Astro page that was given to its layout, is used nowhere else: not by a piece of
/// code (`mine`, the page's islands) and not by another statement of the front matter.
fn only_a_prop(sfc: &Sfc, mine: &[Island], name: &str) -> bool {
    let word = |text: &str| {
        let bytes = text.as_bytes();
        text.match_indices(name)
            .filter(|(at, _)| {
                let before = at.checked_sub(1).and_then(|i| bytes.get(i)).copied().unwrap_or(b' ');
                let after = bytes.get(at.saturating_add(name.len())).copied().unwrap_or(b' ');
                !(before.is_ascii_alphanumeric() || matches!(before, b'_' | b'$') || after.is_ascii_alphanumeric() || matches!(after, b'_' | b'$'))
            })
            .count()
    };
    let in_front: usize = sfc.scripts.iter().map(|s| word(jsx::slice(&sfc.text, s.content))).sum();
    in_front == 1 && mine.iter().all(|i| word(&i.source) == 0)
}

/// Whether an import is one the page needs no code for: components that were all followed, or a stylesheet.
fn import_is_followed(import: &jsx::Import, followed: &BTreeSet<String>) -> bool {
    if import.bindings.is_empty() {
        import.spec.ends_with(".css") && import.spec.starts_with('.')
    } else {
        import.bindings.iter().all(|b| followed.contains(&b.local))
    }
}

/// Whether every import of the file is one the page needs no code for.
fn imports_are_followed(parsed: &Parsed, followed: &BTreeSet<String>) -> bool {
    parsed.imports.iter().all(|i| import_is_followed(i, followed))
}

/// `text` with `region` replaced by the marker on a line of its own, indented as the region's first line was,
/// and the declarations in `dropped` (with their line breaks) removed.
fn with_marker(text: &str, region: jsx::Span, marker: &str, dropped: &[jsx::Span]) -> String {
    let (start, end) = region;
    let line_start = text.get(..start).and_then(|t| t.rfind('\n')).map_or(0, |i| i.saturating_add(1));
    let lead: String = text.get(line_start..).unwrap_or("").chars().take_while(|c| *c == ' ' || *c == '\t').collect();
    let mut dropped: Vec<jsx::Span> = dropped.iter().copied().filter(|d| d.1 <= start || d.0 >= end).collect();
    dropped.sort_unstable();
    // What stands on the marker's line besides the markup, once what is dropped is gone.
    let line_end = text.get(end..).and_then(|t| t.find('\n')).map_or(text.len(), |i| end.saturating_add(i));
    let before = without(text, line_start, start, &dropped);
    let rest_of_line = without(text, end, line_end, &dropped);
    let mut out = without(text, 0, start, &dropped);
    if !before.trim().is_empty() {
        // The markup started after other code on its line: the marker goes on a line of its own.
        out.push('\n');
        out.push_str(&lead);
        out.push_str("  ");
    }
    out.push_str(marker);
    if !rest_of_line.trim().is_empty() {
        out.push('\n');
        out.push_str(&lead);
    }
    out.push_str(&without(text, end, text.len(), &dropped));
    out
}

/// `text[from..to]` without the `spans` that lie inside it (sorted), and the line break after each.
pub(crate) fn without(text: &str, from: usize, to: usize, spans: &[jsx::Span]) -> String {
    let mut out = String::new();
    let mut at = from;
    for span in spans.iter().filter(|s| s.0 >= from && s.1 <= to) {
        out.push_str(text.get(at..span.0).unwrap_or(""));
        at = span.1;
        let rest = text.get(at..to).unwrap_or("");
        if rest.starts_with("\r\n") {
            at = at.saturating_add(2);
        } else if rest.starts_with('\n') {
            at = at.saturating_add(1);
        }
    }
    out.push_str(text.get(at..to).unwrap_or(""));
    out
}

// ---- Eleventy and Jekyll (WC-14e1) ----

/// Whether a page file is Markdown, by its name.
fn is_markdown_file(rel: &str) -> bool {
    let lower = rel.to_ascii_lowercase();
    lower.ends_with(".md") || lower.ends_with(".markdown")
}

/// The front matter keys WebCraft writes on a Markdown page so the generator doesn't run its template language over the text
/// (`docs/design.md` §34.4): read back as nothing to keep.
const MARKDOWN_OWN_KEYS: [&str; 2] = ["render_with_liquid", "templateEngineOverride"];

/// Why a Markdown page that isn't plain isn't read.
const MARKDOWN_NOT_PLAIN: &str =
    "it holds raw HTML, template code, footnotes, maths or a script address, which the site's own Markdown would read differently from WebCraft's";

/// The text of a Markdown file after its front matter, which ends at `after`: without the line break after the closing fence
/// and the last line break, which export writes back.
fn markdown_body(text: &str, after: usize) -> String {
    let rest = text.get(after..).unwrap_or_default();
    let rest = rest.strip_prefix("\r\n").or_else(|| rest.strip_prefix('\n')).unwrap_or(rest);
    rest.strip_suffix('\n').unwrap_or(rest).to_owned()
}

/// The node that carries a Markdown page's text through a layout to `page::read`.
fn markdown_item(source: String, span: jsx::Span) -> Jx {
    Jx::El { name: crate::page::MARKDOWN_TAG.to_owned(), attrs: vec![("source".to_owned(), source)], kids: Vec::new(), span }
}

/// `items` with the one expression island whose text (in `text`) is `{{ page.content | safe }}` or
/// `{{ section.content | safe }}` replaced by `item`, and how many there were (only one is replaced).
fn swap_content(items: Vec<Jx>, text: &str, item: &Jx, found: &mut usize, depth: usize) -> Vec<Jx> {
    let is_content = |span: &jsx::Span| {
        let words: String = text.get(span.0..span.1).unwrap_or_default().split_whitespace().collect::<Vec<_>>().join(" ");
        words == "{{ page.content | safe }}" || words == "{{ section.content | safe }}"
    };
    items
        .into_iter()
        .map(|jx| match jx {
            Jx::Island { span, .. } if is_content(&span) => {
                *found = found.saturating_add(1);
                if *found == 1 { item.clone() } else { jx }
            }
            Jx::El { name, attrs, kids, span } if depth < jsx::MAX_NESTING => {
                Jx::El { name, attrs, kids: swap_content(kids, text, item, found, depth + 1), span }
            }
            other => other,
        })
        .collect()
}

/// Why a Markdown file with no front matter isn't read.
const MARKDOWN_NO_FRONT: &str = "it has no front matter (a title or a layout), so it isn't read as a page; it was skipped";

/// The Eleventy folders that hold no pages.
const ELEVENTY_SKIPPED: [&str; 3] = ["_includes", "_data", "_site"];
/// The Jekyll folders that are not collections.
const JEKYLL_SPECIAL: [&str; 6] = ["_includes", "_layouts", "_data", "_sass", "_plugins", "_site"];

/// The kind of file a template system has that WebCraft doesn't read, from its name.
fn other_template(flavour: Flavour, name: &str) -> Option<&'static str> {
    let lower = name.to_ascii_lowercase();
    let ends = |exts: &[&str]| exts.iter().any(|e| lower.ends_with(e));
    if flavour == Flavour::Askama {
        // askama picks the language of a template from its extension; only `.html` is read.
        return if ends(&[".jinja", ".jinja2", ".j2"]) {
            Some("Jinja (`.jinja`)")
        } else if ends(&[".txt", ".xml", ".svg", ".md", ".json", ".js", ".css"]) {
            Some("templates that aren't HTML")
        } else {
            None
        };
    }
    // Jekyll's, Eleventy's and Hugo's Markdown pages are read (`Project::page_markdown`, `Project::page_hugo`); Zola's are its
    // content files (`Project::zola_pages`).
    if ends(&[".md", ".markdown"]) && !matches!(flavour, Flavour::Jekyll | Flavour::Eleventy | Flavour::Hugo) {
        return Some("Markdown");
    }
    match flavour {
        Flavour::Jekyll | Flavour::Askama | Flavour::Zola => None,
        Flavour::Hugo => {
            if ends(&[".adoc", ".asciidoc"]) {
                Some("AsciiDoc")
            } else if ends(&[".org"]) {
                Some("Org mode")
            } else if ends(&[".rst"]) {
                Some("reStructuredText")
            } else if ends(&[".pdc", ".pandoc"]) {
                Some("Pandoc")
            } else {
                None
            }
        }
        _ => {
            if ends(&[".11ty.js", ".11ty.cjs", ".11ty.mjs"]) {
                Some("JavaScript (`.11ty.js`)")
            } else if ends(&[".webc"]) {
                Some("WebC")
            } else if ends(&[".pug"]) {
                Some("Pug")
            } else if ends(&[".hbs", ".handlebars"]) {
                Some("Handlebars")
            } else if ends(&[".ejs"]) {
                Some("EJS")
            } else if ends(&[".haml"]) {
                Some("Haml")
            } else if ends(&[".mustache"]) {
                Some("Mustache")
            } else {
                None
            }
        }
    }
}

/// Whether `text` starts with a front matter fence.
fn has_front(text: &str) -> bool {
    // YAML (`---`), or TOML (`+++`), which Hugo and Zola write.
    text.lines().next().is_some_and(|l| matches!(l.trim_end(), "---" | "+++"))
}

/// The value of the top-level key `key` in a config file (`key: "…"` or `key = "…"`), read as lines of text. A TOML
/// table ends the top level: what follows it belongs to the table.
fn config_scalar(text: &str, key: &str) -> Option<String> {
    for line in text.lines() {
        if line.starts_with('[') {
            return None;
        }
        let Some(rest) = line.strip_prefix(key).map(str::trim_start) else { continue };
        if let Some(value) = rest.strip_prefix([':', '=']) {
            return template::scalar(value).ok().filter(|t| !t.is_empty());
        }
    }
    None
}

/// The site's title in a Jekyll `_config.yml` (`title: "…"`) or `_config.toml` (`title = "…"`), or a Hugo config.
fn config_title(text: &str) -> Option<String> {
    config_scalar(text, "title")
}

/// The settings of a Hugo config that move where its files are, which aren't read.
fn hugo_moves_things(text: &str) -> bool {
    ["contentDir", "layoutDir", "staticDir", "theme", "themesDir"].iter().any(|key| {
        text.lines()
            .take_while(|l| !l.starts_with('['))
            .any(|l| l.strip_prefix(key).map(str::trim_start).is_some_and(|rest| rest.starts_with([':', '='])))
    })
}

/// Whether an Eleventy config sets `dir` (other folders) or layout aliases, which aren't read.
fn config_moves_things(text: &str) -> bool {
    if text.contains("addLayoutAlias") {
        return true;
    }
    text.match_indices("dir").any(|(at, _)| {
        let before = at.checked_sub(1).and_then(|i| text.as_bytes().get(i)).copied().unwrap_or(b' ');
        let after = text.get(at.saturating_add(3)..).unwrap_or("").trim_start();
        !(before.is_ascii_alphanumeric() || matches!(before, b'_' | b'$' | b'.')) && after.starts_with(':')
    })
}

/// How many places for the page's content (`Jx::Slot`) `nodes` hold.
fn count_slots(nodes: &[Jx]) -> usize {
    let mut count = 0usize;
    let mut todo: Vec<&Jx> = nodes.iter().collect();
    while let Some(node) = todo.pop() {
        match node {
            Jx::Slot { .. } => count = count.saturating_add(1),
            Jx::El { kids, .. } | Jx::Use { kids, .. } | Jx::Frag(kids) => todo.extend(kids.iter()),
            Jx::Text(_) | Jx::Island { .. } => {}
        }
    }
    count
}

/// Whether `nodes` hold anything that isn't plain markup around the page's content: a piece of code, or a part that
/// is drawn by a call.
fn holds_code(nodes: &[Jx]) -> bool {
    let mut todo: Vec<&Jx> = nodes.iter().collect();
    while let Some(node) = todo.pop() {
        match node {
            Jx::Island { .. } | Jx::Use { .. } => return true,
            Jx::El { kids, .. } | Jx::Frag(kids) => todo.extend(kids.iter()),
            Jx::Text(_) | Jx::Slot { .. } => {}
        }
    }
    false
}

/// The layouts a page is wrapped in, and what its shell says.
struct SiteLayout {
    /// The files, the page's own layout first.
    chain: Vec<String>,
    title: Title,
    lang: Option<String>,
    links: Vec<String>,
}

fn read_site(mut project: Project<'_>, others: &[Flavour], name: Option<String>) -> Result<Opened, FolderError> {
    let flavour = project.flavour;
    if flavour == Flavour::Eleventy {
        // The config is read as text, never run.
        for config in ELEVENTY_CONFIGS {
            if !is_plain_file(&project.dir, config) {
                continue;
            }
            let Some(text) = project.read_text(config) else { continue };
            if text.contains("htmlTemplateEngine: \"njk\"") || text.contains("htmlTemplateEngine: 'njk'") {
                project.html_dialect = Dialect::Nunjucks;
            }
            if config_moves_things(&text) {
                project.report.add_once(
                    config,
                    "dir".to_owned(),
                    &[],
                    format!("the settings `dir` or layout aliases in {config:?}"),
                    "the config is not read as code, so other folders and layout names are not followed".to_owned(),
                );
            }
        }
    }
    let name = match flavour {
        Flavour::Jekyll => ["_config.yml", "_config.toml"].iter().find_map(|c| project.read_text(c).and_then(|t| config_title(&t))).or(name),
        Flavour::Hugo => project.hugo_config().or(name),
        Flavour::Askama => {
            project.askama_notes();
            name
        }
        Flavour::Zola => project.read_text("config.toml").and_then(|t| config_title(&t)).or(name),
        _ => name,
    };
    // Zola: the title each content file gives its page, by page name.
    let mut titles: HashMap<String, String> = HashMap::new();
    let mut pages = if flavour == Flavour::Zola { project.zola_pages(&mut titles) } else { project.site_files() };
    if flavour == Flavour::Askama {
        pages = project.askama_pages(pages);
    }
    if pages.is_empty() {
        return Err(FolderError::NoProjectPages);
    }
    if !others.is_empty() {
        let names: Vec<&str> = others.iter().map(|f| f.name()).collect();
        project.report.add(
            "package.json",
            &[],
            format!("the other frameworks the project uses ({})", names.join(", ")),
            format!("only {} source is read", flavour.name()),
        );
    }
    let mut islands: Vec<Island> = Vec::new();
    let mut inputs: Vec<(String, String, Tree, Option<PageCode>)> = Vec::new();
    let mut slugs = BTreeSet::new();
    for (rel, slug) in pages {
        if !slugs.insert(slug.clone()) {
            project.report.add(&rel, &[], format!("the file {rel:?}"), format!("another file is already the page {slug:?}"));
            continue;
        }
        let page = if flavour == Flavour::Hugo {
            project.page_hugo(&rel, &slug, &mut islands)
        } else if is_markdown_file(&rel) {
            project.page_markdown(&rel, &slug)
        } else {
            project.page_site(&rel, &slug, &mut islands)
        };
        if let Some((tree, code)) = page {
            inputs.push((slug, rel, tree, code));
        }
    }
    let mut shells: HashMap<String, (Option<String>, Option<String>)> = HashMap::new();
    for (slug, file, ..) in &inputs {
        // Zola: one template may be the template of many content files, each with its own title.
        let shell = if flavour == Flavour::Zola { project.page_shell.get(file).cloned() } else { project.page_shell.remove(file) };
        if let Some((title, lang)) = shell {
            shells.insert(slug.clone(), (titles.remove(slug).or(title), lang));
        }
    }
    if flavour == Flavour::Zola {
        let slugs: BTreeSet<String> = inputs.iter().map(|(slug, ..)| slug.clone()).collect();
        for (_, _, tree, _) in &mut inputs {
            zola_addresses(tree, &slugs);
        }
    }
    finish(project, inputs, shells, &islands, name)
}

impl Project<'_> {
    /// What a file of an Eleventy or Jekyll site is written in, from its name (and, for a Jekyll page, whether it
    /// has front matter: one without is copied as it is, so it has no delimiters).
    fn site_dialect(&self, rel: &str, text: &str) -> Option<Dialect> {
        let ext = rel.rsplit_once('.').map(|(_, e)| e)?;
        match (self.flavour, ext) {
            (Flavour::Eleventy, "njk") => Some(Dialect::Nunjucks),
            (Flavour::Eleventy, "liquid") => Some(Dialect::Liquid),
            (Flavour::Eleventy, "html") => Some(self.html_dialect),
            (Flavour::Jekyll, "html") if self.site_pages.contains(rel) && !has_front(text) => Some(Dialect::Static),
            (Flavour::Jekyll, "html" | "liquid") => Some(Dialect::Liquid),
            // A Markdown content file is read as a template for its front matter; `page_hugo` takes its text, which is plain (no
            // `<`, no `{`), so the reader finds nothing in it.
            (Flavour::Hugo, "html" | "md" | "markdown") => Some(Dialect::GoTemplate),
            (Flavour::Askama | Flavour::Zola, "html") => Some(Dialect::Jinja),
            _ => None,
        }
    }

    /// The pages of an Eleventy, Jekyll or Hugo site (and the templates of an askama one, which `askama_pages` sorts
    /// into pages and the rest), with their page names, in the order of their paths. The folder is
    /// walked as `page_files` walks a pages folder: the same caps, no link followed. What is left out for being a
    /// template language WebCraft doesn't read, a collection, or a page that stands for many is said.
    fn site_files(&mut self) -> Vec<(String, String)> {
        let jekyll = self.flavour == Flavour::Jekyll;
        let mut found: Vec<(String, String)> = Vec::new();
        let mut folders = vec![self.root.clone()];
        let (mut looked, mut count) = (0usize, 0usize);
        let mut kinds: BTreeSet<&'static str> = BTreeSet::new();
        let mut collections: BTreeSet<String> = BTreeSet::new();
        while let Some(folder) = folders.pop() {
            if looked >= crate::limits::project_entries() {
                self.skip(&folder, Skip::TooManyFiles);
                continue;
            }
            let path = if folder.is_empty() { self.dir.clone() } else { self.dir.join(&folder) };
            let Ok(entries) = fs::read_dir(&path) else { continue };
            let room = crate::limits::project_files().min(crate::limits::project_entries().saturating_sub(looked));
            let mut names: Vec<String> = entries.flatten().take(room).map(|e| e.file_name().to_string_lossy().into_owned()).collect();
            looked = looked.saturating_add(names.len());
            names.sort();
            for name in names {
                if name == "node_modules" || name.starts_with('.') {
                    continue;
                }
                let rel = if folder.is_empty() { name.clone() } else { format!("{folder}/{name}") };
                match self.stat(&rel) {
                    Some(Stat::Folder) => {
                        if jekyll {
                            if name == "vendor" || JEKYLL_SPECIAL.contains(&name.as_str()) {
                                continue;
                            }
                            if name.starts_with('_') {
                                collections.insert(name);
                                continue;
                            }
                        } else if ELEVENTY_SKIPPED.contains(&name.as_str()) {
                            continue;
                        }
                        folders.push(rel);
                    }
                    Some(Stat::Link) => self.skip(&rel, Skip::SymbolicLink),
                    Some(Stat::File(_)) => {
                        if let Some(kind) = other_template(self.flavour, &name) {
                            if kinds.insert(kind) {
                                self.report.add(
                                    &rel,
                                    &[],
                                    format!("the {kind} files, the first is {rel:?}"),
                                    format!("{kind} isn't read as a page of the site; its files were skipped"),
                                );
                            }
                            continue;
                        }
                        let lower = name.to_ascii_lowercase();
                        let is_page = match self.flavour {
                            Flavour::Jekyll => [".html", ".md", ".markdown"].iter().any(|e| lower.ends_with(e)),
                            Flavour::Hugo => [".html", ".md", ".markdown"].iter().any(|e| lower.ends_with(e)),
                            Flavour::Askama => lower.ends_with(".html"),
                            _ => [".njk", ".liquid", ".html", ".md", ".markdown"].iter().any(|e| lower.ends_with(e)),
                        };
                        if !is_page {
                            continue;
                        }
                        if name.contains("{{") || name.contains("{%") {
                            self.report.add(
                                &rel,
                                &[],
                                format!("the file {rel:?}"),
                                "its name holds template code, so it stands for many pages; it was skipped".to_owned(),
                            );
                            continue;
                        }
                        // A Markdown file is a page only with front matter (Jekyll copies one without it as it is, and a
                        // `README.md` is no page): said once here, before its route. Hugo's content files are pages
                        // either way: Hugo draws one with no front matter in its default template.
                        if is_markdown_file(&rel) && self.flavour != Flavour::Hugo && !self.read_text(&rel).is_some_and(|t| has_front(&t)) {
                            self.report.add(&rel, &[], format!("the Markdown file {rel:?}"), MARKDOWN_NO_FRONT.to_owned());
                            continue;
                        }
                        if self.flavour == Flavour::Askama {
                            // Which templates are pages is known once they are read.
                            found.push((rel, String::new()));
                            continue;
                        }
                        if let Some(slug) = self.site_route(&rel, &mut count) {
                            self.site_pages.insert(rel.clone());
                            found.push((rel, slug));
                        }
                    }
                    _ => {}
                }
            }
        }
        if !collections.is_empty() {
            let listed: Vec<String> = collections.into_iter().collect();
            self.report.add(
                "",
                &[],
                format!("the collections ({})", listed.join(", ")),
                "collections aren't read; their files were skipped".to_owned(),
            );
        }
        found.sort();
        found
    }

    /// The page name of the file `rel` of the site's pages folder, when it is a page: a route that stands for many
    /// pages, a name that isn't one, and one past the cap are said, and a route of several parts is flattened.
    fn site_route(&mut self, rel: &str, count: &mut usize) -> Option<String> {
        let inside = rel.strip_prefix(&format!("{}/", self.root)).unwrap_or(rel);
        // Hugo's `_index.html` is its folder's page.
        let index = inside.strip_suffix("_index.html").or_else(|| inside.strip_suffix("_index.md"));
        let routed = match (self.flavour, index) {
            (Flavour::Hugo, Some(folder)) if folder.is_empty() || folder.ends_with('/') => format!("{folder}index.html"),
            _ => inside.to_owned(),
        };
        self.routed_slug(rel, &routed, count)
    }

    /// The page name of the file `rel`, routed as the path `routed` of a site's pages folder (see [`Self::site_route`]).
    fn routed_slug(&mut self, rel: &str, routed: &str, count: &mut usize) -> Option<String> {
        match route(routed, Style::Site) {
            Route::Dynamic => {
                self.report.add(
                    rel,
                    &[],
                    format!("the file {rel:?}"),
                    "a dynamic route stands for many pages, so it is not a page; it was skipped".to_owned(),
                );
                None
            }
            Route::Page { slug, .. } if !valid_slug(&slug) => {
                self.report.add(rel, &[], format!("the file {rel:?}"), format!("{slug:?} isn't a page name (a-z, 0-9 and -); it was skipped"));
                None
            }
            Route::Page { slug, joined } => {
                *count = count.saturating_add(1);
                if *count > crate::limits::folder_pages() {
                    self.skip(rel, Skip::TooManyPages);
                    return None;
                }
                if joined {
                    self.report.add(
                        rel,
                        &[],
                        format!("the route of {rel:?}"),
                        format!("a page name has no parts, so the route was flattened to {slug:?}"),
                    );
                }
                Some(slug)
            }
            Route::NotAPage | Route::Layout => None,
        }
    }

    /// Hugo: reads the config for the site's title and language, and says what it holds that moves files.
    fn hugo_config(&mut self) -> Option<String> {
        let mut title = None;
        for config in HUGO_CONFIGS {
            if !is_plain_file(&self.dir, config) {
                continue;
            }
            let Some(text) = self.read_text(config) else { continue };
            if config.ends_with(".json") {
                self.report.add(
                    config,
                    &[],
                    format!("the config {config:?}"),
                    "JSON config isn't read, so the site's name and language aren't kept".to_owned(),
                );
            } else {
                title = config_title(&text);
                self.lang = config_scalar(&text, "languageCode").or_else(|| config_scalar(&text, "locale"));
                if hugo_moves_things(&text) {
                    self.report.add_once(
                        config,
                        "dirs".to_owned(),
                        &[],
                        format!("the settings of {config:?} that name other folders (`contentDir`, `layoutDir`, `staticDir`, `theme`)"),
                        "the config is not read as code, so other folders and themes are not followed".to_owned(),
                    );
                }
            }
            break;
        }
        title
    }

    /// askama: says what `askama.toml` names that isn't read.
    fn askama_notes(&mut self) {
        let dirs = askama_dirs(&self.dir, &mut *self.read);
        if let Some(bad) = dirs.bad {
            self.report.add(
                "askama.toml",
                &[],
                format!("the folder {bad:?} of `dirs`"),
                "it isn't a folder inside the project, so `templates` is read instead".to_owned(),
            );
        }
        if dirs.more > 0 {
            self.report.add(
                "askama.toml",
                &[],
                format!("the {} folders of `dirs` after the first", dirs.more),
                format!("only the first folder, {:?}, is read", self.root),
            );
        }
    }

    /// askama: of the templates found, the pages. A template that extends another, and that no template extends or
    /// includes. The rest are layouts and parts; a template that can't be read is said.
    fn askama_pages(&mut self, found: Vec<(String, String)>) -> Vec<(String, String)> {
        let mut used: BTreeSet<String> = BTreeSet::new();
        let mut extending: Vec<String> = Vec::new();
        let named = |root: &str, spec: &str| join_rel(root, spec).filter(|r| r.starts_with(&format!("{root}/")));
        for (rel, _) in &found {
            let Some(id) = self.load(rel) else { continue };
            let read = self.files.get(id).map(|f| (f.sfc.as_ref().map(|s| (s.extends.clone(), s.includes.clone())), f.error.clone()));
            let Some((Some((extends, includes)), _)) = read else {
                let why = read.and_then(|(_, e)| e).unwrap_or_default();
                self.report.add(rel, &[], format!("the file {rel:?}"), format!("it can't be read as a template ({why}); it was skipped"));
                continue;
            };
            if let Some(base) = extends.as_deref().and_then(|e| named(&self.root, e)) {
                used.insert(base);
                extending.push(rel.clone());
            }
            used.extend(includes.iter().filter_map(|i| named(&self.root, i)));
        }
        let mut count = 0usize;
        let mut pages = Vec::new();
        for rel in extending.into_iter().filter(|r| !used.contains(r)) {
            if let Some(slug) = self.site_route(&rel, &mut count) {
                self.site_pages.insert(rel.clone());
                pages.push((rel, slug));
            }
        }
        pages.sort();
        pages
    }

    /// Zola: the pages of `content/`, each as the template that draws it and its page name, in the order of their paths;
    /// `titles` gets the title each one's front matter gives. A content file is a page (`about.md`, or `about/index.md`)
    /// or a section's (`_index.md`; the top one is the home page). Its front matter, TOML between two lines `+++`, names
    /// its template (`page.html`, `section.html` or, for the home page, `index.html`, when it names none); its Markdown
    /// text isn't read, which is said. The folder is walked as `site_files` walks one: the same caps, no link followed.
    fn zola_pages(&mut self, titles: &mut HashMap<String, String>) -> Vec<(String, String)> {
        let mut files: Vec<String> = Vec::new();
        let mut others: Vec<String> = Vec::new();
        let mut folders = vec!["content".to_owned()];
        let mut looked = 0usize;
        while let Some(folder) = folders.pop() {
            if looked >= crate::limits::project_entries() {
                self.skip(&folder, Skip::TooManyFiles);
                continue;
            }
            let Ok(entries) = fs::read_dir(self.dir.join(&folder)) else { continue };
            let room = crate::limits::project_files().min(crate::limits::project_entries().saturating_sub(looked));
            let mut names: Vec<String> = entries.flatten().take(room).map(|e| e.file_name().to_string_lossy().into_owned()).collect();
            looked = looked.saturating_add(names.len());
            names.sort();
            for name in names {
                if name.starts_with('.') {
                    continue;
                }
                let rel = format!("{folder}/{name}");
                match self.stat(&rel) {
                    Some(Stat::Folder) => folders.push(rel),
                    Some(Stat::Link) => self.skip(&rel, Skip::SymbolicLink),
                    Some(Stat::File(_)) if name.to_ascii_lowercase().ends_with(".md") => files.push(rel),
                    Some(Stat::File(_)) => others.push(rel),
                    _ => {}
                }
            }
        }
        files.sort();
        others.sort();
        if let Some(first) = others.first() {
            self.report.add(
                first,
                &[],
                format!("the {} files of `content/` that aren't Markdown, the first is {first:?}", others.len()),
                "only content files are read; files kept beside a page aren't".to_owned(),
            );
        }
        let mut count = 0usize;
        let mut pages = Vec::new();
        for rel in files {
            let Some(text) = self.read_text(&rel) else { continue };
            let front = match template::read_zola_front(&text) {
                Ok(Some(front)) => front,
                Ok(None) => {
                    self.report.add(
                        &rel,
                        &[],
                        format!("the file {rel:?}"),
                        "it has no front matter between two lines `+++`, which Zola needs; it was skipped".to_owned(),
                    );
                    continue;
                }
                Err(why) => {
                    self.report.add(&rel, &[], format!("the file {rel:?}"), format!("{why}; it was skipped"));
                    continue;
                }
            };
            for (key, why) in &front.unread {
                self.report.add(&rel, &[], format!("the front matter {key:?}"), format!("{why}; it is not kept"));
            }
            // The page's Markdown (#185c2): kept when plain with absolute links, and put where its template draws the content.
            let body = markdown_body(&text, front.whole.1);
            let mut markdown = None;
            if !body.trim().is_empty() {
                if body.len() <= webcraft_model::MAX_MARKDOWN_BYTES && webcraft_export::markdown::plain_for_folders(&body) {
                    markdown = Some(body);
                } else {
                    self.report.add(
                        &rel,
                        &[],
                        format!("the Markdown text of {rel:?}"),
                        format!("{MARKDOWN_NOT_PLAIN}, or a link that isn't absolute; it isn't kept, and the page is what its template draws"),
                    );
                }
            }
            let inside = rel.strip_prefix("content/").unwrap_or(&rel);
            let (folder, name) = inside.rsplit_once('/').map_or(("", inside), |(f, n)| (f, n));
            let folder_slash = if folder.is_empty() { String::new() } else { format!("{folder}/") };
            let (routed, default) = match name {
                "_index.md" if folder.is_empty() => ("index.html".to_owned(), "index.html"),
                "_index.md" => (format!("{folder_slash}index.html"), "section.html"),
                "index.md" => (format!("{folder_slash}index.html"), "page.html"),
                _ => (format!("{folder_slash}{}.html", name.get(..name.len().saturating_sub(3)).unwrap_or(name)), "page.html"),
            };
            let Some(slug) = self.routed_slug(&rel, &routed, &mut count) else { continue };
            let template = front.layout.clone().unwrap_or_else(|| default.to_owned());
            let Some(file) =
                join_rel("templates", &template).filter(|r| r.starts_with("templates/")).filter(|r| matches!(self.stat(r), Some(Stat::File(_))))
            else {
                self.report.add(
                    &rel,
                    &[],
                    format!("the file {rel:?}"),
                    format!("its template {template:?} isn't a file of `templates/`; it was skipped"),
                );
                continue;
            };
            if let Some(title) = front.title {
                titles.insert(slug.clone(), title);
            }
            if let Some(markdown) = markdown {
                self.zola_markdown.insert(slug.clone(), markdown);
            }
            self.site_pages.insert(file.clone());
            pages.push((file, slug));
        }
        pages
    }

    /// The file a layout name stands for: in `_includes/` (Eleventy; `.njk`, `.liquid` or `.html` added when the
    /// name has no extension) or `_layouts/` (Jekyll; `.html`); Hugo's is always `layouts/_default/baseof.html`, and
    /// askama's is a file of the templates folder.
    fn find_layout(&self, name: &str) -> Option<String> {
        let plain = |rel: String| matches!(self.stat(&rel), Some(Stat::File(_))).then_some(rel);
        match self.flavour {
            Flavour::Hugo => return plain("layouts/_default/baseof.html".to_owned()),
            Flavour::Askama | Flavour::Zola => {
                return join_rel(&self.root, name).filter(|r| r.starts_with(&format!("{}/", self.root))).and_then(plain);
            }
            _ => {}
        }
        let dir = if self.flavour == Flavour::Jekyll { "_layouts" } else { "_includes" };
        let base = join_rel(dir, name).filter(|r| r.starts_with(&format!("{dir}/")))?;
        let has_ext = base.rsplit('/').next().is_some_and(|f| f.contains('.'));
        let exts: &[&str] = if self.flavour == Flavour::Jekyll { &["html"] } else { &["njk", "liquid", "html"] };
        let candidates: Vec<String> = if has_ext { vec![base] } else { exts.iter().map(|e| format!("{base}.{e}")).collect() };
        candidates.into_iter().find(|c| matches!(self.stat(c), Some(Stat::File(_))))
    }

    /// The layouts `name` stands for, followed through the layouts' own front matter (at most 16, none twice), and
    /// what the outermost says about the page's shell; or why they can't be followed.
    fn site_layout(&mut self, name: &str) -> Result<SiteLayout, String> {
        let mut chain: Vec<String> = Vec::new();
        let mut next = Some(name.to_owned());
        let (mut title, mut lang, mut links) = (Title::None, None, Vec::new());
        while let Some(wanted) = next.take() {
            if chain.len() >= jsx::MAX_COMPONENT_DEPTH {
                return Err(format!("the layouts are chained more than {} deep", jsx::MAX_COMPONENT_DEPTH));
            }
            let rel = self.find_layout(&wanted).ok_or_else(|| format!("there is no file for {wanted:?}"))?;
            if chain.contains(&rel) {
                return Err("the layouts lead back to one of themselves".to_owned());
            }
            let id = self.load(&rel).ok_or_else(|| format!("{rel:?} can't be read"))?;
            let file = self.files.get(id).ok_or("it can't be read")?;
            let Some(sfc) = file.sfc.clone() else {
                return Err(format!("{rel:?} can't be read as a template ({})", file.error.clone().unwrap_or_default()));
            };
            chain.push(rel.clone());
            self.layout_files.insert(id);
            if sfc.plan(&|_| false, &|_| false, false, &|_| false).code {
                return Err(format!("{rel:?} holds code besides its markup"));
            }
            if !sfc.is_document() && matches!(sfc.dialect, Dialect::Jinja | Dialect::GoTemplate) {
                return Err(format!("{rel:?} isn't a whole document (it extends another template, or its <html> tag holds code)"));
            }
            let slots = count_slots(&sfc.nodes);
            if slots != 1 {
                return Err(format!("{rel:?} has {slots} places for the page's content, not one"));
            }
            let next_layout = sfc.front.as_ref().and_then(|f| f.layout.clone()).filter(|l| !is_no_layout(l));
            if sfc.is_document() {
                if next_layout.is_some() {
                    return Err(format!("{rel:?} is a whole document and has a layout of its own"));
                }
                let layout = sfc.layout_why().map_err(|why| format!("{rel:?}: {why}"))?;
                (title, lang, links) = (layout.title, layout.lang, layout.links);
            } else {
                next = next_layout;
            }
        }
        Ok(SiteLayout { chain, title, lang, links })
    }

    /// An Eleventy or Jekyll page as a tree and the code around its markup; `None` (and a line in the report)
    /// when it is no page.
    fn page_site(&mut self, rel: &str, slug: &str, islands: &mut Vec<Island>) -> Option<(Tree, Option<PageCode>)> {
        let id = self.load(rel)?;
        let file = self.files.get(id)?;
        let Some(sfc) = file.sfc.clone() else {
            let why = file.error.clone().unwrap_or_default();
            self.report.add(rel, &[], format!("the file {rel:?}"), format!("it can't be read as a template ({why}); it was skipped"));
            return None;
        };
        let front = sfc.front.clone().unwrap_or_default();
        if front.pagination {
            self.report.add(
                rel,
                &[],
                format!("the file {rel:?}"),
                "its front matter has `pagination`, so it stands for many pages; it was skipped".to_owned(),
            );
            return None;
        }
        for (key, why) in &front.unread {
            self.report.add(rel, &[], format!("the front matter {key:?}"), format!("{why}; it is not kept"));
        }
        if let Some(permalink) = front.permalink.as_ref().filter(|p| **p != format!("/{slug}.html")) {
            self.report.add(rel, &[], format!("the permalink {permalink:?}"), "export writes its own permalink; it is not kept".to_owned());
        }
        let syntax = self.syntax_of(id);
        let page_ctx = Rc::new(Ctx { file: id, slot: None });
        let before = islands.len();
        let plan_of = |sfc: &Sfc| sfc.plan(&|_| false, &|_| false, false, &|_| false);
        let plan = plan_of(&sfc);
        // A page that is a whole document is its own shell; otherwise its layouts are.
        let mut shell: Option<(Title, Option<String>, Vec<String>)> = None;
        let mut items = sfc.nodes.clone();
        let mut chain: Vec<String> = Vec::new();
        if sfc.is_document() {
            match sfc.layout_why() {
                Ok(doc) => {
                    items = doc.body.clone();
                    shell = Some((doc.title, doc.lang, doc.links));
                }
                Err(why) => {
                    self.report.add(
                        rel,
                        &[],
                        format!("the file {rel:?}"),
                        format!("it is a whole document that can't be read ({why}); it was skipped"),
                    );
                    return None;
                }
            }
        } else if let Some(layout) = sfc.extends.clone().or_else(|| front.layout.clone()).filter(|l| !is_no_layout(l)) {
            match self.site_layout(&layout) {
                Ok(found) => {
                    shell = Some((found.title, found.lang, found.links));
                    // A page that extends its layout names it in its own code, which is kept, and export writes
                    // the page's own content at the marker: the layout is followed around it, as a front-matter
                    // layout is, so what it draws is read once.
                    chain = found.chain;
                }
                Err(why) => self.report.add(
                    rel,
                    &[],
                    format!("the layout {layout:?}"),
                    format!("it can't be followed ({why}); the page is read as its own markup"),
                ),
            }
        }
        let mut region = sfc.region;
        // A wrapper (a `div` with no attribute) stays in the code when there is code; the markup is what it holds.
        if plan.code
            && !sfc.is_document()
            && let Some(inner) = sfc.lone
            && let [Jx::El { kids, .. }] = sfc.nodes.as_slice()
        {
            let inner = template::trimmed(&sfc.text, inner);
            if inner.0 < inner.1 {
                items = kids.clone();
                region = inner;
            }
        }
        // Zola: the page's Markdown where its template draws the content (#185c2).
        if let Some(source) = self.zola_markdown.get(slug).cloned() {
            let mut found = 0usize;
            let swapped = swap_content(items.clone(), &sfc.text, &markdown_item(source, region), &mut found, 0);
            if found == 1 {
                items = swapped;
            } else {
                self.report.add(
                    rel,
                    &[],
                    format!("the Markdown text of the page {slug:?}"),
                    "its template doesn't draw `{{ page.content | safe }}` exactly once; the text isn't kept".to_owned(),
                );
            }
        }
        let wrap = |items: Vec<Jx>, chain: &[String]| -> Vec<Jx> {
            chain.iter().fold(items, |kids, rel| vec![Jx::Use { local: format!("layout:{rel}"), plain: true, kids, span: region, expr: false }])
        };
        let outer = chain.last().map(|rel| format!("layout:{rel}"));
        let (mut nodes, mut notes, mut truncated, followed) = self.expand_page(wrap(items.clone(), &chain), islands, &page_ctx);
        if outer.is_some_and(|o| !followed.contains(&o)) {
            // Something the layouts draw can't be followed (an include that holds code): the page stands alone.
            islands.truncate(before);
            self.report.add(
                rel,
                &[],
                format!("the layouts of {rel:?}"),
                "they can't be followed (something they hold is code: an expression, a block or an include that is no plain markup); the page is read as its own markup".to_owned(),
            );
            chain.clear();
            (nodes, notes, truncated, _) = self.expand_page(items.clone(), islands, &page_ctx);
        }
        if let [Node::Element(only)] = nodes.as_mut_slice() {
            only.attrs.retain(|(k, v)| !(k == NAME_ATTR && v.is_empty()));
        }
        for (what, why) in notes {
            self.report.add(rel, &[], what, why);
        }
        let (title, lang, links) = match shell {
            Some((Title::Text(text), lang, links)) => (Some(text), lang, links),
            Some((_, lang, links)) => (front.title.clone(), lang, links),
            None => (front.title.clone(), None, Vec::new()),
        };
        self.add_links(&links);
        self.page_shell.insert(rel.to_owned(), (title, lang));
        let Plan { dropped, code } = plan;
        let code = code.then(|| PageCode { syntax, source: with_marker(&sfc.text, region, syntax.marker(), &dropped) });
        let body = Element { name: "body".to_owned(), attrs: Vec::new(), children: nodes };
        let html = Element { name: "html".to_owned(), attrs: Vec::new(), children: vec![Node::Element(body)] };
        Some((Tree { children: vec![Node::Element(html)], truncated }, code))
    }

    /// A Jekyll or Eleventy Markdown page (#185c, `docs/design.md` §34.4): its front matter as an HTML page's is read (`title`,
    /// `layout`, `permalink`), and its text becomes one Markdown element where the layout's content goes, followed as an HTML
    /// page's layout is. Only a page with front matter is one (Jekyll copies a file without it as it is, and a `README.md` is
    /// no page), and only plain Markdown is read ([`webcraft_export::markdown::plain_for_generators`]): text the generator's own Markdown
    /// would read differently (raw HTML, template code, a script address) is skipped and said.
    fn page_markdown(&mut self, rel: &str, slug: &str) -> Option<(Tree, Option<PageCode>)> {
        let text = self.read_text(rel)?;
        let skip = |project: &mut Self, why: &str| {
            project.report.add(rel, &[], format!("the Markdown page {rel:?}"), format!("{why}; it was skipped"));
            None
        };
        let front = match template::read_front(&text, self.flavour == Flavour::Eleventy) {
            Ok(Some(front)) => front,
            Ok(None) => {
                self.report.add(rel, &[], format!("the Markdown file {rel:?}"), MARKDOWN_NO_FRONT.to_owned());
                return None;
            }
            Err(why) => return skip(self, &format!("its front matter can't be read ({why})")),
        };
        if front.pagination {
            return skip(self, "its front matter has `pagination`, so it stands for many pages");
        }
        let source = markdown_body(&text, front.whole.1);
        if source.len() > webcraft_model::MAX_MARKDOWN_BYTES {
            return skip(self, "its text is longer than a Markdown element holds (256 KiB)");
        }
        if !webcraft_export::markdown::plain_for_generators(&source) {
            return skip(self, MARKDOWN_NOT_PLAIN);
        }
        for (key, why) in &front.unread {
            if !MARKDOWN_OWN_KEYS.contains(&key.as_str()) {
                self.report.add(rel, &[], format!("the front matter {key:?}"), format!("{why}; it is not kept"));
            }
        }
        if let Some(permalink) = front.permalink.as_ref().filter(|p| **p != format!("/{slug}.html")) {
            self.report.add(rel, &[], format!("the permalink {permalink:?}"), "export writes its own permalink; it is not kept".to_owned());
        }
        // The file has no template to read; it is registered so the layouts it is wrapped in have a file to point at.
        let id = self.files.len();
        self.index.insert(rel.to_owned(), id);
        self.files.push(File { rel: rel.to_owned(), tsx: false, parsed: None, sfc: None, error: None });
        let page_ctx = Rc::new(Ctx { file: id, slot: None });
        let whole = (0, text.len());
        let item = markdown_item(source, whole);
        let mut chain: Vec<String> = Vec::new();
        let mut shell: Option<(Title, Option<String>, Vec<String>)> = None;
        if let Some(layout) = front.layout.clone().filter(|l| !is_no_layout(l)) {
            match self.site_layout(&layout) {
                Ok(found) => {
                    shell = Some((found.title, found.lang, found.links));
                    chain = found.chain;
                }
                Err(why) => self.report.add(
                    rel,
                    &[],
                    format!("the layout {layout:?}"),
                    format!("it can't be followed ({why}); the page is read as its own text"),
                ),
            }
        }
        let wrap = |items: Vec<Jx>, chain: &[String]| -> Vec<Jx> {
            chain.iter().fold(items, |kids, rel| vec![Jx::Use { local: format!("layout:{rel}"), plain: true, kids, span: whole, expr: false }])
        };
        let outer = chain.last().map(|rel| format!("layout:{rel}"));
        // No island comes from a Markdown page or the plain layouts around it; one that would is no layout followed.
        let mut islands = Vec::new();
        let (mut nodes, mut notes, mut truncated, followed) = self.expand_page(wrap(vec![item.clone()], &chain), &mut islands, &page_ctx);
        if outer.is_some_and(|o| !followed.contains(&o)) || !islands.is_empty() {
            self.report.add(
                rel,
                &[],
                format!("the layouts of {rel:?}"),
                "they can't be followed (something they hold is code); the page is read as its own text".to_owned(),
            );
            islands.clear();
            shell = None;
            (nodes, notes, truncated, _) = self.expand_page(vec![item], &mut islands, &page_ctx);
        }
        for (what, why) in notes {
            self.report.add(rel, &[], what, why);
        }
        let (title, lang, links) = match shell {
            Some((Title::Text(text), lang, links)) => (Some(text), lang, links),
            Some((_, lang, links)) => (front.title.clone(), lang, links),
            None => (front.title.clone(), None, Vec::new()),
        };
        self.add_links(&links);
        self.page_shell.insert(rel.to_owned(), (title, lang));
        let body = Element { name: "body".to_owned(), attrs: Vec::new(), children: nodes };
        let html = Element { name: "html".to_owned(), attrs: Vec::new(), children: vec![Node::Element(body)] };
        Some((Tree { children: vec![Node::Element(html)], truncated }, None))
    }

    /// The stylesheets a layout links, into the site's stylesheet: from the top of the folder, or (Hugo, askama) from
    /// `static/`.
    fn add_links(&mut self, links: &[String]) {
        let base = if matches!(self.flavour, Flavour::Hugo | Flavour::Askama | Flavour::Zola) { "static" } else { "" };
        for href in links {
            if href.contains(':') || href.starts_with("//") {
                continue;
            }
            if let Some(css) = join_rel(base, href.trim_start_matches('/')) {
                self.add_css(css);
            }
        }
    }

    /// A Hugo content file as a tree and the code around its markup; `None` (and a line in the report) when it is no
    /// page. The template it is shown with is looked for as Hugo looks (its `layout`, else `layouts/index.html` for the
    /// home page and `layouts/_default/single.html`), and its `{{ define "main" }}` is read: that holds nothing but
    /// `{{ .Content }}`, and the page is its content file; or it holds more, and with an empty content file the
    /// template is the page's code (export writes it back as `layouts/_default/page-<name>.html`); a plain template
    /// that wraps `{{ .Content }}` once is followed around a content file that has a body, and a template that holds
    /// code is kept as one piece of code and the body is said to be left out. `baseof.html` is followed around all.
    fn page_hugo(&mut self, rel: &str, slug: &str, islands: &mut Vec<Island>) -> Option<(Tree, Option<PageCode>)> {
        let id = self.load(rel)?;
        let file = self.files.get(id)?;
        let Some(sfc) = file.sfc.clone() else {
            let why = file.error.clone().unwrap_or_default();
            if is_markdown_file(rel) {
                // Template code in Markdown the reader couldn't follow: not plain either way.
                self.report.add(rel, &[], format!("the Markdown page {rel:?}"), format!("{MARKDOWN_NOT_PLAIN}; it was skipped"));
            } else {
                self.report.add(rel, &[], format!("the file {rel:?}"), format!("it can't be read as a template ({why}); it was skipped"));
            }
            return None;
        };
        let front = sfc.front.clone().unwrap_or_default();
        for (key, why) in &front.unread {
            self.report.add(rel, &[], format!("the front matter {key:?}"), format!("{why}; it is not kept"));
        }
        // A Markdown content file (#185c2): its text, exactly, is one Markdown element where the template puts `.Content`.
        let markdown = if is_markdown_file(rel) {
            let source = markdown_body(&sfc.text, front.whole.1);
            if source.len() > webcraft_model::MAX_MARKDOWN_BYTES || !webcraft_export::markdown::plain_for_generators(&source) {
                self.report.add(rel, &[], format!("the Markdown page {rel:?}"), format!("{MARKDOWN_NOT_PLAIN}; it was skipped"));
                return None;
            }
            Some(vec![markdown_item(source, sfc.region)])
        } else {
            None
        };
        let own_items = markdown.unwrap_or_else(|| sfc.nodes.clone());
        let page_plan = sfc.plan(&|_| false, &|_| false, false, &|_| false);
        let layout_key = front.layout.clone().filter(|l| !is_no_layout(l));
        let tpl_rel = match &layout_key {
            Some(name) => {
                let file_name = if name.ends_with(".html") { name.clone() } else { format!("{name}.html") };
                join_rel("layouts/_default", &file_name).filter(|r| r.starts_with("layouts/"))
            }
            None if slug == "index" => Some("layouts/index.html".to_owned()),
            None => Some("layouts/_default/single.html".to_owned()),
        };
        let followed_template = |this: &mut Self, why: String| {
            this.report.add(rel, &[], format!("the template of {rel:?}"), format!("{why}; the page is read as its own content"));
        };
        // The page's own template, read: its file, and what it holds.
        let mut tpl: Option<(usize, String, Rc<Sfc>)> = None;
        match tpl_rel {
            None => followed_template(self, format!("the layout {:?} isn't a file of `layouts/`", layout_key.clone().unwrap_or_default())),
            Some(tpl_rel) => match self.stat(&tpl_rel) {
                Some(Stat::File(_)) => match self.load(&tpl_rel) {
                    Some(tid) => match self.files.get(tid).map(|f| (f.sfc.clone(), f.error.clone())) {
                        Some((Some(t), _)) if t.container => tpl = Some((tid, tpl_rel, t)),
                        Some((Some(_), _)) => followed_template(self, format!("{tpl_rel:?} has no `{{{{ define \"main\" }}}}`")),
                        Some((None, why)) => {
                            followed_template(self, format!("{tpl_rel:?} can't be read as a template ({})", why.unwrap_or_default()));
                        }
                        None => {}
                    },
                    None => followed_template(self, format!("{tpl_rel:?} can't be read")),
                },
                _ => followed_template(self, format!("there is no file {tpl_rel:?}")),
            },
        }
        // A page in a folder may have a template for its section, which is not looked for.
        if layout_key.is_none()
            && let Some(section) = rel.strip_prefix("content/").and_then(|r| r.split_once('/')).map(|(s, _)| s)
        {
            let own = ["single.html", "list.html"].iter().any(|n| matches!(self.stat(&format!("layouts/{section}/{n}")), Some(Stat::File(_))));
            if own {
                self.report.add(
                    rel,
                    &[],
                    format!("the templates in `layouts/{section}/`"),
                    "templates of a section aren't looked for, so the page is shown with the default template".to_owned(),
                );
            }
        }
        let tpl_plan = tpl.as_ref().map(|(_, _, t)| t.plan(&|_| false, &|_| false, false, &|_| false));
        let tpl_code = tpl_plan.as_ref().is_some_and(|p| p.code);
        let content_only = tpl.as_ref().is_none_or(|(_, _, t)| !tpl_code && matches!(t.nodes.as_slice(), [Jx::Slot { .. }]));
        enum Mode {
            Content,
            Template,
            Wrap,
            Island,
        }
        let mode = match &tpl {
            _ if content_only => Mode::Content,
            Some(_) if own_items.is_empty() && !page_plan.code => Mode::Template,
            Some((_, _, t)) if count_slots(&t.nodes) == 1 && !tpl_code && !holds_code(&t.nodes) => Mode::Wrap,
            _ => Mode::Island,
        };
        let base = match self.site_layout("baseof") {
            Ok(found) => Some(found),
            Err(why) => {
                self.report.add(
                    rel,
                    &[],
                    "the layout \"baseof\"".to_owned(),
                    format!("it can't be followed ({why}); the page is read as its own markup"),
                );
                None
            }
        };
        let syntax = IslandSyntax::GoTemplate;
        let before = islands.len();
        // What the page is: the file its code is read in, the items, the region of the file the markup is, and the
        // layouts (innermost first) around it.
        let tpl_rel_text = tpl.as_ref().map(|(_, r, _)| r.clone()).unwrap_or_default();
        let (ctx_file, items, source, plan, region, mut chain): (usize, Vec<Jx>, &Sfc, Plan, jsx::Span, Vec<String>) = match (&mode, &tpl) {
            (Mode::Template, Some((tid, _, t))) => {
                // The template is the page's code, whatever it holds: export writes it back as the page's own.
                let dropped = tpl_plan.map(|p| p.dropped).unwrap_or_default();
                (*tid, t.nodes.clone(), &**t, Plan { dropped, code: true }, t.region, Vec::new())
            }
            (Mode::Island, Some((tid, _, t))) => {
                self.report.add(
                    rel,
                    &[],
                    format!("the content of {rel:?}"),
                    format!(
                        "it has a body and a template of its own that holds code ({tpl_rel_text:?}); the template is kept as one piece of code and the body is not kept"
                    ),
                );
                let plan = Plan { dropped: Vec::new(), code: false };
                (*tid, vec![Jx::Island { span: t.region, expr: false }], &**t, plan, t.region, Vec::new())
            }
            (Mode::Wrap, Some((_, r, _))) => (id, own_items.clone(), &sfc, page_plan, sfc.region, vec![r.clone()]),
            _ => (id, own_items.clone(), &sfc, page_plan, sfc.region, Vec::new()),
        };
        let page_ctx = Rc::new(Ctx { file: ctx_file, slot: None });
        // The base wraps every page, a page that is its own template included: export writes the page's own content
        // in that template, and the base draws the rest.
        if let Some(found) = base.as_ref() {
            chain.extend(found.chain.clone());
        }
        let wrap = |items: Vec<Jx>, chain: &[String]| -> Vec<Jx> {
            chain.iter().fold(items, |kids, rel| vec![Jx::Use { local: format!("layout:{rel}"), plain: true, kids, span: region, expr: false }])
        };
        let outer = chain.last().map(|rel| format!("layout:{rel}"));
        let (mut nodes, mut notes, mut truncated, followed) = self.expand_page(wrap(items.clone(), &chain), islands, &page_ctx);
        if outer.is_some_and(|o| !followed.contains(&o)) {
            islands.truncate(before);
            self.report.add(
                rel,
                &[],
                format!("the layouts of {rel:?}"),
                "they can't be followed (something they hold is code: an expression, a block or a partial that is no plain markup); the page is read as its own markup".to_owned(),
            );
            chain.clear();
            (nodes, notes, truncated, _) = self.expand_page(items.clone(), islands, &page_ctx);
        }
        if let [Node::Element(only)] = nodes.as_mut_slice() {
            only.attrs.retain(|(k, v)| !(k == NAME_ATTR && v.is_empty()));
        }
        for (what, why) in notes {
            self.report.add(rel, &[], what, why);
        }
        let fallback_lang = self.lang.clone();
        let (title, lang, links) = match base {
            Some(found) => {
                let lang = found.lang.or(fallback_lang);
                match found.title {
                    Title::Text(text) => (Some(text), lang, found.links),
                    _ => (front.title.clone(), lang, found.links),
                }
            }
            None => (front.title.clone(), fallback_lang, Vec::new()),
        };
        self.add_links(&links);
        self.page_shell.insert(rel.to_owned(), (title, lang));
        let Plan { dropped, code } = plan;
        let code = code.then(|| PageCode { syntax, source: with_marker(&source.text, region, syntax.marker(), &dropped) });
        let body = Element { name: "body".to_owned(), attrs: Vec::new(), children: nodes };
        let html = Element { name: "html".to_owned(), attrs: Vec::new(), children: vec![Node::Element(body)] };
        Some((Tree { children: vec![Node::Element(html)], truncated }, code))
    }

    /// What `layout:<file>` (a layout, around a page), `include:<name>` (an `{% include %}` of a file in `_includes/`,
    /// or of askama's templates folder) or `partial:<name>` (Hugo's `{{ partial "name" . }}`, drawn only by a layout
    /// and the partials it draws) stands for: its markup, when it holds no code. A layout's slot takes what the tag
    /// holds.
    fn site_component(&mut self, from: usize, local: &str) -> Option<(usize, Jx)> {
        if let Some(rel) = local.strip_prefix("layout:") {
            let id = self.load(rel)?;
            let sfc = self.files.get(id)?.sfc.as_ref()?;
            let nodes = if sfc.is_document() { sfc.layout()?.body } else { sfc.nodes.clone() };
            return Some((id, Jx::Frag(nodes)));
        }
        let rel = if let Some(spec) = local.strip_prefix("include:") {
            let dir = if matches!(self.flavour, Flavour::Askama | Flavour::Zola) { self.root.clone() } else { "_includes".to_owned() };
            join_rel(&dir, spec).filter(|r| r.starts_with(&format!("{dir}/")))?
        } else {
            // Elsewhere a partial is code, as it is in the template of a page.
            let spec = local.strip_prefix("partial:").filter(|_| self.layout_files.contains(&from))?;
            join_rel("layouts/partials", spec).filter(|r| r.starts_with("layouts/partials/"))?
        };
        let id = self.load(&rel)?;
        let sfc = self.files.get(id)?.sfc.as_ref()?;
        if sfc.is_document() {
            return None;
        }
        let code = match self.holds_code.get(&id) {
            Some(code) => *code,
            None => sfc.plan(&|_| false, &|_| false, false, &|_| false).code,
        };
        self.holds_code.insert(id, code);
        if code {
            return None;
        }
        let sfc = self.files.get(id)?.sfc.as_ref()?;
        let nodes = Jx::Frag(sfc.nodes.clone());
        if local.starts_with("partial:") {
            self.layout_files.insert(id);
        }
        Some((id, nodes))
    }
}

/// A layout name that says there is none.
fn is_no_layout(name: &str) -> bool {
    matches!(name, "none" | "null" | "false" | "")
}

impl Loader for Project<'_> {
    fn text(&self, file: usize) -> &str {
        let Some(f) = self.files.get(file) else { return "" };
        f.parsed.as_ref().map(|p| p.text.as_str()).or_else(|| f.sfc.as_ref().map(|s| s.text.as_str())).unwrap_or("")
    }

    fn syntax(&self, file: usize) -> IslandSyntax {
        self.syntax_of(file)
    }

    fn name(&self, local: &str) -> String {
        if let Some(spec) = local.strip_prefix("include:").or_else(|| local.strip_prefix("partial:")) {
            let file = spec.rsplit('/').next().unwrap_or(spec);
            return kebab(file.rsplit_once('.').map_or(file, |(stem, _)| stem));
        }
        if local.starts_with("layout:") {
            return String::new();
        }
        kebab(local)
    }

    fn component(&mut self, from: usize, local: &str) -> Option<(usize, Jx)> {
        if self.flavour.is_site() {
            return self.site_component(from, local);
        }
        let (id, imported) = self.component_file(from, local)?;
        if self.flavour.dialect().is_some() {
            // A component of a `.vue` or `.svelte` file is its default export, and is followed when it holds no
            // code of its own: imports of components and stylesheets, and for Svelte its children.
            let flavour = self.flavour;
            let sfc = self.files.get(id)?.sfc.as_ref()?;
            if imported.is_some() {
                return None;
            }
            if sfc.is_document() {
                // A layout is followed only as the tag a page is made of, which `page_layout` has looked at.
                return if self.active_layout == Some((from, id)) { Some((id, Jx::Frag(sfc.layout()?.body))) } else { None };
            }
            let code = match self.holds_code.get(&id) {
                Some(code) => *code,
                // A style block that can't be read (another language, `module`, `:deep`) is code: following the
                // component would lose it.
                None => sfc.plan(&|i| component_import(flavour, i), &|k| sfc.styles.get(k).is_some_and(|s| s.readable), true, &|_| false).code,
            };
            self.holds_code.insert(id, code);
            if code {
                return None;
            }
            let sfc = self.files.get(id)?.sfc.as_ref()?;
            return Some((id, Jx::Frag(sfc.nodes.clone())));
        }
        let name = imported.as_deref().unwrap_or("default");
        match &self.files.get(id)?.parsed.as_ref()?.export(name)?.returned {
            Returned::One { root, .. } => Some((id, root.clone())),
            _ => None,
        }
    }

    fn followed(&mut self, file: usize) {
        if !self.styled.insert(file) {
            return;
        }
        let Some((rel, Some(sfc))) = self.files.get(file).map(|f| (f.rel.clone(), f.sfc.clone())) else { return };
        self.take_styles(&rel, &sfc);
    }
}

/// Whether an import of a component file is of a component of the project or a stylesheet: what a followed
/// component may import.
fn component_import(flavour: Flavour, import: &jsx::Import) -> bool {
    if import.bindings.is_empty() {
        return import.spec.ends_with(".css") && import.spec.starts_with('.');
    }
    import.spec.starts_with('.') && is_source(flavour, &import.spec) && import.bindings.iter().all(|b| b.imported.is_none())
}
