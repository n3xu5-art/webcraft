//! WC-27a: the component files of a site at export (`docs/design.md` §23): read from the site's folder, checked against the hash the node
//! pins, carried beside the backend's files with the interface, and listed as problems; and the interface file itself.

use std::path::PathBuf;

use webcraft_export::{
    FileFault, OutFile, Problem, WIT, WIT_PATH, backend, check, containers, has_components, read_components, read_plain, sha256_hex,
    write_component_files,
};
use webcraft_model::{
    Backend, Collection, Element, Field, FieldKind, Flow, Grants, Input, MAX_COMPONENT_BYTES, Method, Node, NodeKind, Page, Port, Response, Service,
    Site, Tag, Trigger,
};

fn text(max: u32) -> FieldKind {
    FieldKind::Text { max }
}

/// The bytes of a "component": the export never runs them, so a few bytes will do.
const WASM: &[u8] = b"\0asm\x01\0\0\0 and then some bytes";

fn slug_maker(file: &str, sha256: &str, grants: Grants) -> NodeKind {
    NodeKind::Component {
        file: file.into(),
        sha256: sha256.into(),
        inputs: vec![Field::new("title", text(100)).required()],
        outputs: vec![Field::new("slug", text(100)).required()],
        grants,
    }
}

fn site_of(nodes: Vec<(&str, NodeKind)>) -> Site {
    let mut flow_nodes: Vec<Node> = nodes
        .into_iter()
        .map(|(id, kind)| Node::new(id, kind).with_input("title", Input::wire("trigger", "title")).then(Port::Next, "answer"))
        .collect();
    let first = flow_nodes.first().map(|n| n.id.clone());
    flow_nodes.push(Node::new("answer", NodeKind::Respond { response: Response::Json { fields: vec![] } }));
    let flow = Flow {
        id: "slugify".into(),
        trigger: Trigger::Request { method: Method::Post, path: "/api/slug".into(), fields: vec![Field::new("title", text(100)).required()] },
        start: first,
        nodes: flow_nodes,
        access: Default::default(),
    };
    let backend = Backend {
        collections: vec![Collection { name: "orders".into(), fields: vec![Field::new("item", text(100))], shown_to: None }],
        flows: vec![flow],
        ..Backend::default()
    };
    Site {
        style_island: None,
        fonts: Vec::new(),
        handover: false,
        designer: None,
        handover_note: None,
        profile: Default::default(),
        canary_days: webcraft_model::DEFAULT_CANARY_DAYS,
        island_scripts: Default::default(),
        time_zone: None,
        sitemap: true,
        version_address: None,
        mirrors: Vec::new(),
        mirror: None,
        backend,
        host: None,
        name: "Shop".into(),
        lang: "en".into(),
        pages: vec![Page {
            slug: "index".into(),
            title: "Shop".into(),
            body: vec![Element::new(Tag::Main, "Main")],
            code: None,
            access: Default::default(),
            inputs: Vec::new(),
            item: None,
            feed: None,
        }],
        breakpoints: vec![],
        tokens: vec![],
        theme: webcraft_model::Theme::default(),
    }
}

fn good_site() -> Site {
    site_of(vec![("make", slug_maker("components/slug_maker.wasm", &sha256_hex(WASM), Grants::default()))])
}

fn reader(bytes: &'static [u8]) -> impl FnMut(&str) -> Result<Vec<u8>, FileFault> {
    move |rel| if rel == "components/slug_maker.wasm" { Ok(bytes.to_vec()) } else { Err(FileFault::Missing) }
}

#[test]
fn sha256_hex_is_the_standard_digest() {
    assert_eq!(sha256_hex(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
    assert_eq!(sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
}

#[test]
fn a_good_component_file_is_read_and_kept_with_its_path() {
    let found = read_components(&good_site(), reader(WASM)).expect("read");
    assert_eq!(found.len(), 1);
    assert_eq!((found[0].path.as_str(), found[0].bytes.as_slice()), ("components/slug_maker.wasm", WASM));
    // Two nodes naming one file read it once, and both must agree with it.
    let hash = sha256_hex(WASM);
    let twice = site_of(vec![
        ("one", slug_maker("components/slug_maker.wasm", &hash, Grants::default())),
        ("two", slug_maker("components/slug_maker.wasm", &hash, Grants::default())),
    ]);
    let mut reads = 0;
    let found = read_components(&twice, |rel| {
        reads += 1;
        reader(WASM)(rel)
    })
    .expect("read");
    assert_eq!((found.len(), reads), (1, 1));
}

#[test]
fn a_missing_file_is_refused_naming_it() {
    let why = read_components(&good_site(), |_| Err::<Vec<u8>, _>(FileFault::Missing)).expect_err("refused").to_string();
    assert!(
        why.contains("components/slug_maker.wasm") && why.contains("make") && why.contains("slugify") && why.contains("isn't in the site's folder"),
        "{why}"
    );
    let why = read_components(&good_site(), |_| Err::<Vec<u8>, _>(FileFault::NotPlain)).expect_err("refused").to_string();
    assert!(why.contains("isn't a plain file"), "{why}");
    let why = read_components(&good_site(), |_| Err::<Vec<u8>, _>(FileFault::Outside)).expect_err("refused").to_string();
    assert!(why.contains("outside"), "{why}");
    let why = read_components(&good_site(), |_| Err::<Vec<u8>, _>(FileFault::Unreadable("busy".into()))).expect_err("refused").to_string();
    assert!(why.contains("can't be read") && why.contains("busy"), "{why}");
}

#[test]
fn a_file_that_isnt_the_pinned_bytes_is_refused_with_both_hashes() {
    let why = read_components(&good_site(), reader(b"other bytes")).expect_err("refused").to_string();
    assert!(why.contains(&sha256_hex(b"other bytes")) && why.contains(&sha256_hex(WASM)) && why.contains("accepts the new hash"), "{why}");
    // Two nodes pinning different bytes of one file can't both be true.
    let twice = site_of(vec![
        ("one", slug_maker("components/slug_maker.wasm", &sha256_hex(WASM), Grants::default())),
        ("two", slug_maker("components/slug_maker.wasm", &sha256_hex(b"another"), Grants::default())),
    ]);
    let why = read_components(&twice, reader(WASM)).expect_err("refused").to_string();
    assert!(why.contains("two"), "{why}");
}

#[test]
fn a_file_over_16_mib_is_refused() {
    assert_eq!(MAX_COMPONENT_BYTES, 16 * 1024 * 1024);
    let limit = usize::try_from(MAX_COMPONENT_BYTES).expect("fits");
    let big = vec![0u8; limit + 1];
    let site = site_of(vec![("make", slug_maker("components/slug_maker.wasm", &sha256_hex(&big), Grants::default()))]);
    let why = read_components(&site, |_| Ok::<_, FileFault>(big.clone())).expect_err("refused").to_string();
    assert!(why.contains("over 16 MiB"), "{why}");
    let why = read_components(&site, |_| Err::<Vec<u8>, _>(FileFault::TooBig)).expect_err("refused").to_string();
    assert!(why.contains("over 16 MiB"), "{why}");
    // Exactly 16 MiB is allowed.
    let exact = vec![0u8; limit];
    let site = site_of(vec![("make", slug_maker("components/slug_maker.wasm", &sha256_hex(&exact), Grants::default()))]);
    assert_eq!(read_components(&site, |_| Ok::<_, FileFault>(exact.clone())).expect("read").len(), 1);
}

#[test]
fn a_site_without_components_reads_nothing_and_carries_no_interface() {
    let mut plain = good_site();
    plain.backend.flows[0].nodes.remove(0);
    plain.backend.flows[0].start = None;
    assert!(!has_components(&plain));
    let found = read_components(&plain, |_| -> Result<Vec<u8>, FileFault> { panic!("nothing should be read") }).expect("nothing");
    assert!(found.is_empty());
    let files = backend::files(&plain);
    assert!(!files.iter().any(|f| f.path.starts_with("wit/") || f.path.starts_with("components/")));
    assert!(!files.iter().any(|f| f.contents.contains("COPY --chmod=0644 components/")));
}

#[test]
fn the_interface_goes_beside_the_backends_files_when_there_is_a_component() {
    let site = good_site();
    assert!(has_components(&site));
    let files = backend::files(&site);
    let wit = files.iter().find(|f| f.path == WIT_PATH).expect("the interface is written");
    assert_eq!(wit.path, "wit/webcraft-node.wit");
    assert_eq!(wit.contents, WIT);
    // The component's own OpenAPI is the same as for a site without it: a component is a node, not an interface.
    let mut without = site.clone();
    without.backend.flows[0].nodes[0].kind = NodeKind::Respond { response: Response::Json { fields: vec![] } };
    without.backend.flows[0].nodes[0].inputs.clear();
    without.backend.flows[0].nodes[0].next.clear();
    let a = files.iter().find(|f| f.path == backend::OPENAPI).expect("openapi");
    let b = backend::files(&without);
    assert_eq!(a.contents, b.iter().find(|f| f.path == backend::OPENAPI).expect("openapi").contents);
}

#[test]
fn the_files_are_written_beside_the_backend_and_the_site_folder_is_read_without_following_links() {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("wasm_components");
    let _ = std::fs::remove_dir_all(&root);
    let folder = root.join("site");
    let out = root.join("out");
    std::fs::create_dir_all(folder.join("components")).expect("folder");
    std::fs::write(folder.join("components/slug_maker.wasm"), WASM).expect("file");
    let read = |rel: &str| read_plain(&folder, rel, MAX_COMPONENT_BYTES);
    let found = read_components(&good_site(), read).expect("read from the folder");
    assert_eq!(found[0].bytes, WASM);
    let written: Vec<OutFile> = backend::files(&good_site());
    let paths = write_component_files(&out, &written, &found).expect("written");
    assert_eq!(paths, vec!["components/slug_maker.wasm".to_owned()]);
    assert_eq!(std::fs::read(out.join("components/slug_maker.wasm")).expect("copied"), WASM);
    // A site with no components writes nothing.
    assert!(write_component_files(&out, &written, &[]).expect("nothing").is_empty());
    // The reader refuses a missing file, a path that leaves the folder, a link and a file over its limit.
    assert_eq!(read_plain(&folder, "components/missing.wasm", 100), Err(FileFault::Missing));
    assert_eq!(read_plain(&folder, "../site/components/slug_maker.wasm", 100), Err(FileFault::Outside));
    assert_eq!(read_plain(&folder, "/etc/passwd", 100), Err(FileFault::Outside));
    assert_eq!(read_plain(&folder, "components/slug_maker.wasm", 5), Err(FileFault::TooBig));
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(folder.join("components/slug_maker.wasm"), folder.join("components/linked.wasm")).expect("link");
        assert_eq!(read_plain(&folder, "components/linked.wasm", 100), Err(FileFault::NotPlain));
        std::os::unix::fs::symlink(&folder, folder.join("loop")).expect("link");
        assert_eq!(read_plain(&folder, "loop/components/slug_maker.wasm", 100), Err(FileFault::NotPlain));
    }
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_container_export_copies_components_only_when_there_are_some() {
    let split = |mut site: Site| {
        site.backend.services = vec![Service {
            id: "web".into(),
            collections: site.backend.collections.iter().map(|c| c.name.clone()).collect(),
            flows: site.backend.flows.iter().map(|f| f.id.clone()).collect(),
        }];
        site
    };
    let with = containers::files(&split(good_site()), None);
    let containerfile = &with.iter().find(|f| f.path == "deploy/Containerfile").expect("a Containerfile").contents;
    assert!(containerfile.contains("COPY --chmod=0644 components/ /site/components/"), "{containerfile}");
    let mut plain = good_site();
    plain.backend.flows[0].nodes.remove(0);
    plain.backend.flows[0].start = None;
    let without = containers::files(&split(plain), None);
    let containerfile = &without.iter().find(|f| f.path == "deploy/Containerfile").expect("a Containerfile").contents;
    assert!(!containerfile.contains("components/") && !containerfile.contains("COPY --chmod=0644 components/"), "{containerfile}");
}

#[test]
fn check_reports_each_component_once_with_its_grants_in_words() {
    let none = check(&good_site());
    let found: Vec<&Problem> = none.iter().filter(|p| matches!(p, Problem::Component { .. })).collect();
    assert_eq!(found.len(), 1);
    let said = found[0].to_string();
    assert!(said.contains("\"make\"") && said.contains("\"slugify\"") && said.contains("can't check") && said.contains("has no grants"), "{said}");
    assert_eq!(found[0].ax(), None);

    let granted = Grants { read: vec!["orders".into()], write: vec!["orders".into()], http: vec!["https://api.example.org".into()] };
    let site = site_of(vec![
        ("make", slug_maker("components/slug_maker.wasm", &sha256_hex(WASM), granted.clone())),
        ("again", slug_maker("components/slug_maker.wasm", &sha256_hex(WASM), Grants::default())),
    ]);
    let all = check(&site);
    let components: Vec<&Problem> = all.iter().filter(|p| matches!(p, Problem::Component { .. })).collect();
    assert_eq!(components.len(), 2, "one for each component node");
    let said = components[0].to_string();
    assert_eq!(granted.words(), "can read orders; can change orders; can send requests to https://api.example.org");
    assert!(said.contains(&granted.words()), "{said}");
    // A site with none has none.
    let mut plain = good_site();
    plain.backend.flows[0].nodes.remove(0);
    plain.backend.flows[0].start = None;
    assert!(!check(&plain).iter().any(|p| matches!(p, Problem::Component { .. })));
}

#[test]
fn grants_in_words_for_one_two_and_three_things() {
    let g = |r: &[&str], w: &[&str], h: &[&str]| Grants {
        read: r.iter().map(|s| (*s).to_owned()).collect(),
        write: w.iter().map(|s| (*s).to_owned()).collect(),
        http: h.iter().map(|s| (*s).to_owned()).collect(),
    };
    assert_eq!(g(&[], &[], &[]).words(), "has no grants");
    assert_eq!(g(&["a", "b", "c"], &[], &[]).words(), "can read a, b and c");
    assert_eq!(g(&[], &["a", "b"], &["https://x.org"]).words(), "can change a and b; can send requests to https://x.org");
}

// ---- the interface file ----

fn wit_file() -> String {
    std::fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../wit/webcraft-node.wit")).expect("wit/webcraft-node.wit")
}

/// The lockfile has no WIT parser (`wit-parser`), and `wasm-tools` isn't a dependency, so the file is checked as text, for the names the
/// design (§23.1) and a component's author depend on.
#[test]
fn the_wit_file_names_the_package_the_worlds_the_value_and_run() {
    let wit = wit_file();
    assert_eq!(wit, WIT, "the file the export carries is the one in wit/");
    let lines: Vec<&str> = wit.lines().map(str::trim).filter(|l| !l.starts_with("//")).collect();
    let has = |needle: &str| lines.contains(&needle);
    assert!(has("package webcraft:node@0.1.0;"));
    assert!(has("world node {") && has("world node-with-store {"));
    assert!(has("interface types {") && has("interface store {"));
    // The value variant mirrors the field kinds, and a list holds scalars (WIT has no recursive types).
    assert!(has("variant value {") && has("variant scalar {"));
    for case in ["text(string),", "number(f64),", "yes-no(bool),", "date(string),", "reference(string),", "list(list<scalar>),"] {
        assert!(has(case), "the case {case} is missing");
    }
    assert_eq!(lines.iter().filter(|l| **l == "text(string),").count(), 2, "scalar and value both have text");
    // The one export, with its exact type.
    assert!(has("export run: func(inputs: list<tuple<string, value>>) -> result<list<tuple<string, value>>, string>;"), "run's signature is missing");
    assert_eq!(lines.iter().filter(|l| l.starts_with("export ")).count(), 1);
    // The base world imports only the clocks and the random source; the store is a second world's.
    let imports: Vec<&&str> = lines.iter().filter(|l| l.starts_with("import ")).collect();
    for l in &imports {
        assert!(l.starts_with("import wasi:clocks/") || l.starts_with("import wasi:random/") || **l == "import store;", "{l}");
    }
    assert!(imports.iter().any(|l| l.starts_with("import wasi:clocks/")) && imports.iter().any(|l| l.starts_with("import wasi:random/")));
    assert_eq!(imports.iter().filter(|l| ***l == "import store;").count(), 1, "the store is imported by one world only");
    let node_world = wit.split("world node {").nth(1).and_then(|rest| rest.split("\n}").next()).expect("the node world");
    assert!(!node_world.contains("store"), "the base world has no store");
    for banned in ["wasi:http", "wasi:filesystem", "wasi:sockets", "wasi:cli", "wasi:io"] {
        assert!(!lines.iter().any(|l| l.starts_with("import ") && l.contains(banned)), "{banned} is imported");
    }
    // The store's four functions.
    for f in ["get: func(", "list: func(", "insert: func(", "update: func("] {
        assert!(lines.iter().any(|l| l.starts_with(f)), "{f} is missing");
    }
    // The braces are balanced.
    assert_eq!(wit.matches('{').count(), wit.matches('}').count());
}
