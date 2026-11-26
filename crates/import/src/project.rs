//! Opening a React, Preact, Solid, Vue or Svelte project's source as a site (`docs/design.md` §12.1 item 3,
//! WC-14c2 and WC-14d1).
//!
//! A folder with a `package.json` that names `svelte` or `@sveltejs/kit`, `vue` or `nuxt`, `solid-js`, `react` or
//! `preact` (the first of them in that order wins) is a project. Its pages are the files under `src/pages/`,
//! `pages/`, `app/` (React) and `src/routes/` (SvelteKit) that return JSX or are `.vue` or `.svelte` files,
//! routed by their names, or `src/App.<ext>` when no folder holds a page; each page's JSX, or its template,
//! becomes an element tree (`jsx`, `template`) that goes through `page::read` as a page of HTML does, so tags,
//! content rules, classes and styles are the HTML importer's. What can't be drawn becomes islands and page
//! code, so exporting the site back to its own target loses nothing.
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

use crate::folder::{FolderError, MAX_FOLDER_BYTES, MAX_FOLDER_PAGES, Skip, Skipped, read_folder};
use crate::jsx::{self, Ctx, Jx, Loader, Parsed, Returned, State, slice};
use crate::page::Island;
use crate::report::Report;
use crate::template::{self, Dialect, Sfc};
use crate::{ImportReport, Input, assemble, sheet};

/// The largest file read, in bytes: a source file, a stylesheet, a page's shell.
pub const MAX_PROJECT_FILE_BYTES: u64 = 1024 * 1024;
/// The most files read from one project, besides `package.json`.
pub const MAX_PROJECT_FILES: usize = 2000;
/// The most names looked at in a project's page folders, all of them together.
const MAX_PROJECT_ENTRIES: usize = 20_000;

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
}

/// The language a project's source is written for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Flavour {
    React,
    Solid,
    Vue,
    Svelte,
}

impl Flavour {
    /// The folders pages are read from, in this order.
    fn roots(self) -> &'static [(&'static str, Style)] {
        match self {
            Flavour::React | Flavour::Solid => &[("src/pages", Style::Files), ("pages", Style::Files), ("app", Style::App)],
            Flavour::Vue => &[("src/pages", Style::Files), ("pages", Style::Files)],
            Flavour::Svelte => &[("src/pages", Style::Files), ("pages", Style::Files), ("src/routes", Style::Kit)],
        }
    }

    fn name(self) -> &'static str {
        match self {
            Flavour::React => "React",
            Flavour::Solid => "Solid",
            Flavour::Vue => "Vue",
            Flavour::Svelte => "Svelte",
        }
    }

    /// The reader for the files of a framework that has its own syntax.
    fn dialect(self) -> Option<Dialect> {
        match self {
            Flavour::Vue => Some(Dialect::Vue),
            Flavour::Svelte => Some(Dialect::Svelte),
            Flavour::React | Flavour::Solid => None,
        }
    }

    /// The extensions of a source file of this flavour.
    fn extensions(self) -> &'static [&'static str] {
        match self {
            Flavour::React | Flavour::Solid => &[".tsx", ".jsx", ".js"],
            Flavour::Vue => &[".vue"],
            Flavour::Svelte => &[".svelte"],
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
        (Flavour::Svelte, has("svelte") || has("@sveltejs/kit")),
        (Flavour::Vue, has("vue") || has("nuxt")),
        (Flavour::Solid, has("solid-js")),
        (Flavour::React, has("react") || has("preact")),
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
    let path = dir.join("package.json");
    let meta = fs::symlink_metadata(&path).ok()?;
    if !meta.is_file() || meta.len() > MAX_PROJECT_FILE_BYTES {
        return None;
    }
    read_file(&path).ok()
}

/// Opens the folder `dir`: a project when its `package.json` names a framework, else a folder of HTML pages
/// and a stylesheet ([`read_folder`]). The one function the command line and the editor open a folder with;
/// each passes its own way of reading one file, and says the reasons in its own words.
pub fn open_folder(dir: &Path, mut read_file: impl FnMut(&Path) -> Result<String, String>) -> Result<Opened, FolderError> {
    if let Some(text) = read_manifest(dir, &mut read_file)
        && let Manifest { flavour: Some(flavour), others, name } = manifest(&text)
    {
        return read_project(dir, &mut read_file, flavour, &others, name);
    }
    let files = read_folder(dir, read_file)?;
    let (site, report) = crate::import(&files.pages, &files.css);
    Ok((site, report, files.skipped))
}

/// Reads the project in `dir`. The folder needs a `package.json` that names a framework; without one it is
/// [`FolderError::NoProjectPages`].
pub fn read(dir: &Path, mut read_file: impl FnMut(&Path) -> Result<String, String>) -> Result<Opened, FolderError> {
    match read_manifest(dir, &mut read_file).map(|text| manifest(&text)) {
        Some(Manifest { flavour: Some(flavour), others, name }) => read_project(dir, &mut read_file, flavour, &others, name),
        _ => Err(FolderError::NoProjectPages),
    }
}

/// A file of the project that was read.
struct File {
    rel: String,
    /// TypeScript with JSX (`.tsx`), or JavaScript with JSX.
    tsx: bool,
    parsed: Option<Parsed>,
    /// A `.vue` or `.svelte` file, read.
    sfc: Option<Sfc>,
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
        report: Report::default(),
    };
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
    for (slug, ..) in &inputs {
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
    let sheet = sheet::prepare(&css, &mut report);
    let inputs: Vec<Input> = inputs
        .into_iter()
        .map(|(slug, file, mut tree, code)| {
            if let Some((title, lang)) = shells.get(&slug) {
                shell_into(&mut tree, title.as_deref(), lang.as_deref());
            }
            Input { slug, file, tree, code }
        })
        .collect();
    let (site, report) = assemble(sheet, report, inputs, &islands, name);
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
    let app_style = style != Style::Files;
    if app_style {
        if style == Style::Kit && stem == "+layout" {
            return Route::Layout;
        }
        if stem != if style == Style::Kit { "+page" } else { "page" } {
            return Route::NotAPage;
        }
        parts.retain(|p| !(p.starts_with('(') && p.ends_with(')')));
    } else {
        // Next's own files, and its API routes, are no pages.
        if stem.starts_with('_') || parts.first() == Some(&"api") {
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
        if self.reads >= MAX_PROJECT_FILES {
            self.skip(rel, Skip::TooManyFiles);
            return None;
        }
        if len > MAX_PROJECT_FILE_BYTES {
            self.skip(rel, Skip::FileTooBig);
            return None;
        }
        if self.bytes.saturating_add(len) > MAX_FOLDER_BYTES {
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
                if looked >= MAX_PROJECT_ENTRIES {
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
                let room = MAX_PROJECT_FILES.min(MAX_PROJECT_ENTRIES.saturating_sub(looked));
                let mut names: Vec<String> = entries.flatten().take(room).map(|e| e.file_name().to_string_lossy().into_owned()).collect();
                looked = looked.saturating_add(names.len());
                names.sort();
                for name in names {
                    if name == "node_modules" || name.starts_with('.') {
                        continue;
                    }
                    let rel = format!("{folder}/{name}");
                    match self.stat(&rel) {
                        Some(Stat::Folder) => folders.push(rel),
                        Some(Stat::Link) => self.skip(&rel, Skip::SymbolicLink),
                        Some(Stat::File(_)) if is_source(self.flavour, &name) => {
                            let in_root = rel.strip_prefix(root).map_or("", |r| r.trim_start_matches('/'));
                            match route(in_root, style) {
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
                                    if count > MAX_FOLDER_PAGES {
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
                            }
                        }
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
        let dialect = self.flavour.dialect().filter(|_| is_source(self.flavour, rel));
        let (mut parsed, mut sfc, mut error) = (None, None, None);
        match dialect {
            Some(dialect) => match template::read(&text, dialect) {
                Ok(read) => sfc = Some(read),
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
        let tsx = self.files.get(file).is_some_and(|f| f.tsx);
        match (self.flavour, tsx) {
            (Flavour::Vue, _) => IslandSyntax::Vue,
            (Flavour::Svelte, _) => IslandSyntax::Svelte,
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

    /// A `.vue` or `.svelte` page as a tree and the code around its markup.
    fn page_sfc(&mut self, rel: &str, id: usize, sfc: &Sfc, islands: &mut Vec<Island>) -> Option<(Tree, Option<PageCode>)> {
        let syntax = self.syntax_of(id);
        let page_ctx = Rc::new(Ctx { file: id, slot: None });
        let before = islands.len();
        let (mut nodes, mut notes, mut truncated, mut followed) = self.expand_page(sfc.nodes.clone(), islands, &page_ctx);
        let plan_of =
            |followed: &BTreeSet<String>| sfc.plan(&|i| import_is_followed(i, followed), &|k| sfc.styles.get(k).is_some_and(|s| s.readable), false);
        let mut plan = plan_of(&followed);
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
                plan = plan_of(&followed);
            }
        }
        for (what, why) in notes {
            self.report.add(rel, &[], what, why);
        }
        self.take_styles(rel, sfc);
        let code = plan.code.then(|| PageCode { syntax, source: with_marker(&sfc.text, region, syntax.marker(), &plan.dropped) });
        let body = Element { name: "body".to_owned(), attrs: Vec::new(), children: nodes };
        let html = Element { name: "html".to_owned(), attrs: Vec::new(), children: vec![Node::Element(body)] };
        Some((Tree { children: vec![Node::Element(html)], truncated }, code))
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
    let before = text.get(line_start..start).unwrap_or("");
    let rest_of_line = text.get(end..).unwrap_or("").split('\n').next().unwrap_or("");
    let lead: String = text.get(line_start..).unwrap_or("").chars().take_while(|c| *c == ' ' || *c == '\t').collect();
    let mut dropped: Vec<jsx::Span> = dropped.iter().copied().filter(|d| d.1 <= start || d.0 >= end).collect();
    dropped.sort_unstable();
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

impl Loader for Project<'_> {
    fn text(&self, file: usize) -> &str {
        let Some(f) = self.files.get(file) else { return "" };
        f.parsed.as_ref().map(|p| p.text.as_str()).or_else(|| f.sfc.as_ref().map(|s| s.text.as_str())).unwrap_or("")
    }

    fn syntax(&self, file: usize) -> IslandSyntax {
        self.syntax_of(file)
    }

    fn name(&self, local: &str) -> String {
        kebab(local)
    }

    fn component(&mut self, from: usize, local: &str) -> Option<(usize, Jx)> {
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
        let id = self.load(&rel)?;
        if self.flavour.dialect().is_some() {
            // A component of a `.vue` or `.svelte` file is its default export, and is followed when it holds no
            // code of its own: imports of components and stylesheets, and for Svelte its children.
            let flavour = self.flavour;
            let sfc = self.files.get(id)?.sfc.as_ref()?;
            if imported.is_some() {
                return None;
            }
            let code = match self.holds_code.get(&id) {
                Some(code) => *code,
                // A style block that can't be read (another language, `module`, `:deep`) is code: following the
                // component would lose it.
                None => sfc.plan(&|i| component_import(flavour, i), &|k| sfc.styles.get(k).is_some_and(|s| s.readable), true).code,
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
