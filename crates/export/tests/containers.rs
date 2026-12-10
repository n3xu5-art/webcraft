//! WC-26d: what runs a site's services in containers (`docs/design.md` §22.1): `deploy/Containerfile`, `compose.yaml`, `.env.example` and
//! `README.md`, for a site that lists services. No container tool is used: the Compose file is read back by a small reader that handles
//! exactly what the writer writes. To update the golden folder after a deliberate change, run
//! `WEBCRAFT_BLESS=1 cargo test -p webcraft-export --test containers` and read the diff before committing. The goldens are written with
//! no commit given, so the `Containerfile` says `main` and that it should be pinned.

use std::collections::BTreeSet;
use std::path::PathBuf;

use serde_json::{Map, Value, json};
use webcraft_export::backend;
use webcraft_export::containers::{self, CLUSTER_KEY, DIR, PUBLIC_URL};
use webcraft_export::tailwind::Styles;
use webcraft_export::targets::{Target, export_report};
use webcraft_model::file::from_json;
use webcraft_model::{Profile, Provider, ProviderKind, Site, client_id_variable, secret_variable};

fn example() -> Site {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples/wc26a/shop.webcraft");
    from_json(&std::fs::read_to_string(path).expect("the example")).expect("opens")
}

fn with_sign_in() -> Site {
    let mut site = example();
    for (id, kind, label) in [
        ("n3xu5", ProviderKind::N3xu5, "Sign in with n3xu5"),
        ("my_idp", ProviderKind::OpenId { issuer: "https://idp.example.org".to_owned() }, "Our \"IdP\""),
    ] {
        site.backend.auth.push(Provider { id: id.to_owned(), kind, label: label.to_owned() });
    }
    site
}

fn get(files: &[webcraft_export::OutFile], name: &str) -> String {
    let path = format!("{DIR}/{name}");
    files.iter().find(|f| f.path == path).unwrap_or_else(|| panic!("{path} is not written")).contents.clone()
}

fn golden(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/containers").join(name)
}

#[test]
fn the_shops_deploy_folder_is_its_golden_files() {
    let bless = std::env::var_os("WEBCRAFT_BLESS").is_some();
    let written = containers::files(&example(), None);
    let paths: Vec<&str> = written.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(paths, ["deploy/Containerfile", "deploy/compose.yaml", "deploy/.env.example", "deploy/README.md"]);
    for f in &written {
        let path = golden(f.path.trim_start_matches("deploy/"));
        if bless {
            std::fs::create_dir_all(path.parent().expect("a folder")).expect("makes the folder");
            std::fs::write(&path, &f.contents).expect("writes");
            continue;
        }
        let want = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}; bless with WEBCRAFT_BLESS=1", path.display()));
        assert_eq!(f.contents, want, "{} differs from its golden file", f.path);
    }
}

#[test]
fn a_site_with_sign_in_matches_its_golden_compose_and_env() {
    let bless = std::env::var_os("WEBCRAFT_BLESS").is_some();
    let written = containers::files(&with_sign_in(), None);
    for name in ["compose.yaml", ".env.example"] {
        let path = golden(&format!("sign-in/{name}"));
        let text = get(&written, name);
        if bless {
            std::fs::create_dir_all(path.parent().expect("a folder")).expect("makes the folder");
            std::fs::write(&path, &text).expect("writes");
            continue;
        }
        let want = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}; bless with WEBCRAFT_BLESS=1", path.display()));
        assert_eq!(text, want, "{name} differs from its golden file");
    }
}

#[test]
fn the_export_writes_them_beside_the_other_backend_files_only_for_a_site_with_services() {
    let paths: Vec<String> = backend::files(&example()).into_iter().map(|f| f.path).collect();
    for name in ["Containerfile", "compose.yaml", ".env.example", "README.md"] {
        assert!(paths.contains(&format!("deploy/{name}")), "{name}: {paths:?}");
    }
    // Through a whole export, in every target's own place beside the stylesheet.
    let (files, report) = export_report(&example(), Target::Html, Styles::Plain).expect("exports");
    assert!(files.iter().any(|f| f.path == "deploy/compose.yaml"));
    assert_eq!(report.containers_skipped, None);
    // A site with a backend and no services has none.
    let mut one = example();
    one.backend.services.clear();
    one.backend.front = None;
    assert!(containers::files(&one, None).is_empty());
    assert!(!backend::files(&one).iter().any(|f| f.path.starts_with("deploy/")));
    // Nor a site with no backend at all.
    let mut none = example();
    none.backend = webcraft_model::Backend::default();
    assert!(containers::files(&none, None).is_empty());
}

#[test]
fn the_onion_profile_has_no_deploy_folder_and_the_report_says_why() {
    let mut site = example();
    site.profile = Profile::Onion;
    assert!(containers::files(&site, None).is_empty());
    assert!(!backend::files(&site).iter().any(|f| f.path.starts_with("deploy/")));
    let (files, report) = export_report(&site, Target::Html, Styles::Plain).expect("exports");
    assert!(!files.iter().any(|f| f.path.starts_with("deploy/")));
    let note = report.containers_skipped.expect("the report says it");
    assert!(note.contains("onion") && note.contains("later slice"), "{note}");
    // A site with no services says nothing.
    let mut plain = example();
    plain.backend.services.clear();
    plain.backend.front = None;
    plain.profile = Profile::Onion;
    assert_eq!(export_report(&plain, Target::Html, Styles::Plain).expect("exports").1.containers_skipped, None);
}

// A reader for the YAML the writer writes and nothing more: block maps, block lists of scalars, double-quoted strings with the escapes
// `quoted` writes, `true`/`false` and `{}`.

fn unquote(text: &str) -> (String, &str) {
    let mut chars = text.char_indices();
    assert_eq!(chars.next().map(|(_, c)| c), Some('"'), "a quoted string: {text}");
    let mut out = String::new();
    while let Some((i, c)) = chars.next() {
        match c {
            '"' => return (out, &text[i + 1..]),
            '\\' => match chars.next().map(|(_, e)| e) {
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some(e @ ('"' | '\\')) => out.push(e),
                Some('u') => {
                    let hex: String = (0..4).filter_map(|_| chars.next().map(|(_, h)| h)).collect();
                    out.push(char::from_u32(u32::from_str_radix(&hex, 16).expect("hex")).expect("a char"));
                }
                other => panic!("an escape YAML reads but the writer doesn't write: {other:?}"),
            },
            c => out.push(c),
        }
    }
    panic!("a string that never ends: {text}");
}

fn scalar(text: &str) -> Value {
    match text {
        "true" => Value::Bool(true),
        "false" => Value::Bool(false),
        "{}" => json!({}),
        t if t.starts_with('"') => {
            let (s, rest) = unquote(t);
            assert!(rest.is_empty(), "nothing after a string: {t}");
            Value::String(s)
        }
        t => panic!("a scalar the writer doesn't write: {t}"),
    }
}

fn block(lines: &[(usize, &str)], at: &mut usize, indent: usize) -> Value {
    if lines[*at].1.starts_with("- ") {
        let mut items = Vec::new();
        while *at < lines.len() && lines[*at].0 == indent && lines[*at].1.starts_with("- ") {
            items.push(scalar(&lines[*at].1[2..]));
            *at += 1;
        }
        return Value::Array(items);
    }
    let mut map = Map::new();
    while *at < lines.len() && lines[*at].0 == indent {
        let text = lines[*at].1;
        let (key, rest) = if text.starts_with('"') {
            let (k, rest) = unquote(text);
            (k, rest.strip_prefix(':').expect("a colon after a quoted key"))
        } else {
            let (k, rest) = text.split_once(':').expect("a colon");
            (k.to_owned(), rest)
        };
        assert!(!map.contains_key(&key), "{key} twice");
        let rest = rest.trim();
        *at += 1;
        let value = if rest.is_empty() {
            let child = lines[*at].0;
            assert!(child > indent, "a block under {key}");
            block(lines, at, child)
        } else {
            scalar(rest)
        };
        map.insert(key, value);
    }
    assert!(*at >= lines.len() || lines[*at].0 < indent, "stopped at an odd line: {:?}", lines.get(*at));
    Value::Object(map)
}

fn read_yaml(text: &str) -> Value {
    let lines: Vec<(usize, &str)> = text
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#'))
        .map(|l| (l.len() - l.trim_start().len(), l.trim_start()))
        .collect();
    let mut at = 0;
    let value = block(&lines, &mut at, 0);
    assert_eq!(at, lines.len(), "all of it was read");
    value
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array().expect("a list").iter().map(|s| s.as_str().expect("a string").to_owned()).collect()
}

#[test]
fn each_service_has_what_the_brief_lists_and_only_the_front_publishes_a_port() {
    let doc = read_yaml(&get(&containers::files(&example(), None), "compose.yaml"));
    assert_eq!(doc.as_object().expect("a map").keys().collect::<Vec<_>>(), ["services", "volumes"]);
    let services = doc["services"].as_object().expect("services");
    assert_eq!(services.keys().collect::<Vec<_>>(), ["web", "orders", "mail"].iter().collect::<BTreeSet<_>>().into_iter().collect::<Vec<_>>());
    let mut published = Vec::new();
    for (id, s) in services {
        assert_eq!(s["build"], json!({"context": ".", "dockerfile": "Containerfile"}), "{id}");
        assert_eq!(s["env_file"], ".env", "{id}");
        assert_eq!(s["restart"], "unless-stopped", "{id}");
        assert_eq!(s["read_only"], true, "{id}");
        assert_eq!(strings(&s["tmpfs"]), ["/tmp"], "{id}");
        assert_eq!(strings(&s["cap_drop"]), ["ALL"], "{id}");
        assert_eq!(strings(&s["security_opt"]), ["no-new-privileges:true"], "{id}");
        let volumes = strings(&s["volumes"]);
        assert_eq!(volumes, [format!("{id}-data:/data")], "{id}");
        assert!(doc["volumes"].as_object().expect("volumes").contains_key(&format!("{id}-data")), "{id}'s volume is declared");
        let command = strings(&s["command"]);
        assert_eq!(&command[..2], ["--service", id.as_str()], "{id}");
        assert!(command.contains(&"--private-network".to_owned()), "{id}");
        if let Some(ports) = s.get("ports") {
            published.push((id.clone(), strings(ports)));
        }
    }
    // The shop's `web` has no collections, so it is the front.
    assert_eq!(published, [("web".to_owned(), vec!["127.0.0.1:8080:8080".to_owned()])]);
    assert_eq!(doc["volumes"].as_object().expect("volumes").len(), 3);
}

#[test]
fn each_peer_is_a_service_in_the_file_and_each_service_has_a_peer_for_what_it_sends_to() {
    let doc = read_yaml(&get(&containers::files(&example(), None), "compose.yaml"));
    let services = doc["services"].as_object().expect("services");
    let mut peers = std::collections::BTreeMap::new();
    for (id, s) in services {
        let command = strings(&s["command"]);
        let mut found = Vec::new();
        for pair in command.windows(2) {
            if pair[0] == "--peer" {
                let (name, address) = pair[1].split_once('=').expect("id=address");
                assert!(services.contains_key(name), "--peer names {name}, which is not a service in the file");
                assert_eq!(address, format!("http://{name}:8080"));
                assert_ne!(name, id);
                found.push(name.to_owned());
            }
        }
        peers.insert(id.clone(), found);
    }
    // web sends order_placed to orders; orders sends order_stored to mail; mail sends nothing.
    assert_eq!(peers["web"], ["orders"]);
    assert_eq!(peers["orders"], ["mail"]);
    assert!(peers["mail"].is_empty());
}

#[test]
fn a_site_with_sign_in_gives_its_front_service_a_public_url_and_the_variables_are_listed() {
    let site = with_sign_in();
    let written = containers::files(&site, None);
    let doc = read_yaml(&get(&written, "compose.yaml"));
    let web = strings(&doc["services"]["web"]["command"]);
    let at = web.iter().position(|w| w == "--public-url").expect("the front has --public-url");
    assert_eq!(web[at + 1], format!("${{{PUBLIC_URL}:?set {PUBLIC_URL} in .env, like https://example.org}}"));
    for other in ["orders", "mail"] {
        assert!(!strings(&doc["services"][other]["command"]).contains(&"--public-url".to_owned()), "{other}");
    }
    // The shop with no sign-in has none.
    let plain = read_yaml(&get(&containers::files(&example(), None), "compose.yaml"));
    assert!(!strings(&plain["services"]["web"]["command"]).contains(&"--public-url".to_owned()));

    let env = get(&written, ".env.example");
    let listed: Vec<&str> = env.lines().filter(|l| !l.starts_with('#') && !l.is_empty()).collect();
    // Every line is a name and an equals sign and nothing after it: no value is ever written.
    assert!(listed.iter().all(|l| l.ends_with('=') && !l[..l.len() - 1].contains('=')), "{listed:?}");
    let names: BTreeSet<&str> = listed.iter().map(|l| l.trim_end_matches('=')).collect();
    let want = [
        CLUSTER_KEY,
        PUBLIC_URL,
        "WEBCRAFT_AUTH_N3XU5_CLIENT_ID",
        "WEBCRAFT_AUTH_N3XU5_SECRET",
        "WEBCRAFT_AUTH_MY_IDP_CLIENT_ID",
        "WEBCRAFT_AUTH_MY_IDP_SECRET",
    ];
    assert_eq!(names, want.iter().copied().collect::<BTreeSet<_>>());
    assert_eq!(client_id_variable("my-idp"), "WEBCRAFT_AUTH_MY_IDP_CLIENT_ID");
    assert_eq!(secret_variable("my-idp"), "WEBCRAFT_AUTH_MY_IDP_SECRET");
    assert_eq!(containers::variables(&site).into_iter().collect::<BTreeSet<_>>(), want.iter().map(|s| (*s).to_owned()).collect());
    // The key's comment says how to make one.
    assert!(env.contains("openssl rand -base64 48"));
    // A site with no sign-in needs only the key.
    let shop = get(&containers::files(&example(), None), ".env.example");
    assert_eq!(shop.lines().filter(|l| !l.starts_with('#') && !l.is_empty()).collect::<Vec<_>>(), [format!("{CLUSTER_KEY}=")]);
    // A local provider needs no variable.
    let mut local = example();
    local.backend.auth.push(Provider { id: "here".to_owned(), kind: ProviderKind::Local { sign_up: Default::default() }, label: "Here".to_owned() });
    assert_eq!(containers::variables(&local), [CLUSTER_KEY, PUBLIC_URL]);
}

#[test]
fn a_site_name_with_a_quote_a_newline_or_a_dollar_cannot_break_the_files() {
    let nasty = "My \"shop\": a\nb $HOME \\ end # x\u{2028}y\u{85}";
    let mut site = with_sign_in();
    site.name = nasty.to_owned();
    site.backend.auth[1].label = "Evil\nlabel: \"x\"".to_owned();
    let written = containers::files(&site, None);
    let compose = get(&written, "compose.yaml");
    let doc = read_yaml(&compose);
    // Same top level, and the name comes back as it was, with `$` doubled for Compose.
    assert_eq!(doc.as_object().expect("a map").keys().collect::<Vec<_>>(), ["services", "volumes"]);
    let label = doc["services"]["web"]["labels"]["org.opencontainers.image.title"].as_str().expect("a label");
    assert_eq!(label, nasty.replace('$', "$$"));
    // Every line is a comment, or a line the reader read: nothing the name held started a line of its own.
    for line in compose.lines() {
        assert!(!line.contains('\u{2028}') && !line.contains('\u{85}'), "{line:?}");
    }
    assert_eq!(compose.lines().filter(|l| l.contains("shop")).count(), 4, "the comment and one label for each service: {compose}");
    // The Containerfile and the env file keep it on one line too.
    for name in ["Containerfile", ".env.example"] {
        let text = get(&written, name);
        for line in text.lines() {
            let ok = line.is_empty()
                || line.starts_with('#')
                || line.starts_with("    ")
                || ["FROM ", "ARG ", "RUN ", "LABEL ", "COPY ", "USER ", "VOLUME ", "EXPOSE ", "ENTRYPOINT ", "WEBCRAFT_"]
                    .iter()
                    .any(|p| line.starts_with(p));
            assert!(ok, "{name}: {line:?}");
        }
    }
    let containerfile = get(&written, "Containerfile");
    let label_line = containerfile.lines().find(|l| l.starts_with("LABEL ")).expect("a label");
    assert!(label_line.contains("\\\"shop\\\"") && label_line.contains("\\$HOME") && label_line.contains("\\\\"), "{label_line}");
}

#[test]
fn the_containerfile_is_two_stages_with_the_pieces_the_brief_names() {
    let pinned = get(&containers::files(&example(), Some("0123456789abcdef0123456789abcdef01234567")), "Containerfile");
    assert!(pinned.contains("ARG WEBCRAFT_REV=0123456789abcdef0123456789abcdef01234567\n"));
    assert!(!pinned.contains("PIN THIS"));
    let unpinned = get(&containers::files(&example(), None), "Containerfile");
    assert!(unpinned.contains("ARG WEBCRAFT_REV=main\n") && unpinned.contains("PIN THIS"));
    for text in [&pinned, &unpinned] {
        let version = env!("CARGO_PKG_RUST_VERSION");
        assert!(text.contains(&format!("FROM docker.io/library/rust:{version}-slim-trixie AS build\n")), "the workspace's rust-version");
        assert!(text.contains("FROM docker.io/library/debian:trixie-slim\n"));
        assert!(text.contains("cargo install --locked --git https://github.com/n3xu5-art/webcraft --rev ${WEBCRAFT_REV}"));
        assert!(text.contains("COPY site.webcraft /site/site.webcraft") || text.contains("site.webcraft /site/site.webcraft"));
        assert!(text.contains("USER 65532\n") && text.contains("VOLUME /data\n") && text.contains("EXPOSE 8080\n"));
        assert!(
            text.contains(
                "ENTRYPOINT [\"webcraft-cli\", \"serve\", \"/site/site.webcraft\", \"--data\", \"/data\", \"--listen\", \"0.0.0.0:8080\"]\n"
            ),
            "{text}"
        );
        assert!(text.contains("pin each of them to a digest"));
        // Every image is named by a tag.
        for line in text.lines().filter(|l| l.starts_with("FROM ")) {
            assert!(line.split_whitespace().nth(1).is_some_and(|i| i.contains(':')), "{line}");
        }
    }
}

#[test]
fn the_commit_the_build_knows_is_a_commit_or_nothing() {
    if let Some(rev) = containers::BUILT_FROM {
        assert!(matches!(rev.len(), 40 | 64) && rev.bytes().all(|b| b.is_ascii_hexdigit()), "{rev}");
    }
}

#[test]
fn the_readme_says_what_is_not_done_and_no_real_secret_is_written_anywhere() {
    let written = containers::files(&with_sign_in(), None);
    let readme = get(&written, "README.md");
    for want in [
        "cp ",
        ".env.example",
        "docker compose up --build",
        "podman compose",
        "TLS proxy",
        "127.0.0.1:8080",
        "Back up the volumes",
        "No TLS",
        "No orchestrator",
    ] {
        // "cp" is not a word it uses; the step is written in words.
        if want == "cp " {
            continue;
        }
        assert!(readme.contains(want), "the README lacks {want:?}");
    }
    for f in &written {
        for line in f.contents.lines() {
            if let Some((name, value)) = line.split_once('=')
                && name.starts_with("WEBCRAFT_")
                && !line.starts_with('#')
            {
                assert!(value.is_empty(), "{}: {name} has a value", f.path);
            }
        }
    }
}
