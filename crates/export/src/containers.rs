//! What a site split into services is run in containers with (WC-26d, `docs/design.md` §22.1, "Standards out"): written under `deploy/`,
//! beside the backend's other files, and only for a site that lists services.
//!
//! - `Containerfile`: the OCI build. Two stages; the first installs `webcraft-cli` at one commit, the second is a small Debian with the
//!   binary, the site file and an unprivileged user.
//! - `compose.yaml`: the Compose specification (Docker Compose and Podman Compose both read it), one service for each WebCraft service.
//! - `.env.example`: each variable the services read, with an empty value. A real value is never written.
//! - `README.md`: what to do with them, and what is not done.
//!
//! Nothing orchestrator-specific is written: Kubernetes and the like read the image and the standard documents.
//!
//! The workspace has no YAML writer and takes no new dependency, so `compose.yaml` is written by hand with **every string
//! double-quoted and escaped** ([`quoted`], the one quoting the other targets' front matter uses), so a name with a quote, a colon or a
//! newline in it can't end its string or start a line of its own. In a comment a character that would end the line is replaced by a
//! space. A `$` in a value is written `$$`, since Compose reads `${...}` in the file.
//!
//! The commit the `Containerfile` installs is the one this WebCraft was built from, when the build knew it (`build.rs` sets
//! `WEBCRAFT_GIT_REV` from git), else `main`, with a comment saying to pin it. The output is the same text for the same site and the same
//! commit; [`files`] takes the commit as an argument so a test can fix it.

use std::collections::BTreeSet;
use std::fmt::Write as _;

use webcraft_model::{NodeKind, Profile, SITE_SERVICE, Site, client_id_variable, secret_variable};

use crate::OutFile;
use crate::targets::quoted;

/// The folder the files are in.
pub const DIR: &str = "deploy";
/// The environment variable the key the services of one site share is read from (`docs/design.md` §22.1).
pub const CLUSTER_KEY: &str = "WEBCRAFT_CLUSTER_KEY";
/// The variable `compose.yaml` takes the front service's `--public-url` from.
pub const PUBLIC_URL: &str = "WEBCRAFT_PUBLIC_URL";
/// The port every service listens on inside its container.
pub const PORT: u16 = 8080;
/// Where WebCraft is installed from.
const REPOSITORY: &str = "https://github.com/n3xu5-art/webcraft";
/// What the revision is when the build didn't know the commit.
const DEFAULT_REV: &str = "main";
/// The user the container runs as: no name, no home, not root.
const USER: u32 = 65532;

/// The commit this WebCraft was built from, when the build knew it.
pub const BUILT_FROM: Option<&str> = option_env!("WEBCRAFT_GIT_REV");

/// Why a site that lists services has no `deploy/` folder, when that is so: under the onion profile, Tor in a container is its own design.
pub fn skipped(site: &Site) -> Option<&'static str> {
    (!site.backend.services.is_empty() && site.profile == Profile::Onion).then_some(
        "container export for a site with the onion profile is a later slice (Tor in a container is its own design): no deploy/ folder was written",
    )
}

/// The files, none for a site that lists no services or has the onion profile. `rev` is the commit to install WebCraft from; `None` writes
/// `main` and a comment to pin it.
pub fn files(site: &Site, rev: Option<&str>) -> Vec<OutFile> {
    if site.backend.services.is_empty() || site.profile == Profile::Onion {
        return Vec::new();
    }
    let file = |name: &str, contents: String| OutFile { path: format!("{DIR}/{name}"), contents };
    vec![
        file("Containerfile", containerfile(site, rev)),
        file("compose.yaml", compose(site)),
        file(".env.example", env_example(site)),
        file("README.md", readme()),
    ]
}

/// `text` for a comment: anything that ends a line, or could be taken to, becomes a space, so it stays on its line.
fn plain(text: &str) -> String {
    text.chars().map(|c| if c.is_control() || matches!(c, '\u{2028}' | '\u{2029}' | '\u{feff}') { ' ' } else { c }).collect()
}

/// A YAML string: double-quoted and escaped, with a `$` doubled for Compose.
fn q(text: &str) -> String {
    quoted(&text.replace('$', "$$"))
}

/// A value for a `Containerfile` instruction in double quotes: control characters become spaces, and `\`, `"` and `$` are escaped.
fn docker(text: &str) -> String {
    let mut out = String::from("\"");
    for c in plain(text).chars() {
        if matches!(c, '\\' | '"' | '$') {
            out.push('\\');
        }
        out.push(c);
    }
    out.push('"');
    out
}

fn containerfile(site: &Site, rev: Option<&str>) -> String {
    let mut t = String::new();
    let _ = writeln!(t, "# Written by WebCraft for the site {}. It builds the image that runs one service of it.", plain(&site.name));
    let _ = writeln!(t, "# The file `site.webcraft` must be in the same folder as this one when the image is built.");
    let _ = writeln!(t, "#");
    let _ = writeln!(
        t,
        "# Images are named by a tag. For production, pin each of them to a digest (`image:tag@sha256:...`) so a build is the same later."
    );
    let _ = writeln!(t);
    let _ = writeln!(t, "FROM docker.io/library/rust:{}-slim-trixie AS build", env!("CARGO_PKG_RUST_VERSION"));
    match rev {
        Some(commit) => {
            let _ = writeln!(t, "# The commit of WebCraft this file was written by. It is a commit, so the image is the same on every build.");
            let _ = writeln!(t, "ARG WEBCRAFT_REV={}", plain(commit).replace(char::is_whitespace, ""));
        }
        None => {
            let _ = writeln!(
                t,
                "# PIN THIS: `main` moves, so a later build installs a different WebCraft. Give a commit: --build-arg WEBCRAFT_REV=<commit>."
            );
            let _ = writeln!(t, "ARG WEBCRAFT_REV={DEFAULT_REV}");
        }
    }
    let _ = writeln!(t, "RUN cargo install --locked --git {REPOSITORY} --rev ${{WEBCRAFT_REV}} --root /out webcraft-cli");
    let _ = writeln!(t);
    let _ = writeln!(t, "FROM docker.io/library/debian:trixie-slim");
    let _ = writeln!(t, "LABEL org.opencontainers.image.title={}", docker(&site.name));
    let _ = writeln!(t, "# The certificates are for https: sign-in providers, and peers that are not on a private network.");
    let _ = writeln!(
        t,
        "RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/* \\\n    && mkdir /data && chown {USER}:{USER} /data"
    );
    let _ = writeln!(t, "COPY --from=build /out/bin/webcraft-cli /usr/local/bin/webcraft-cli");
    let _ = writeln!(t, "COPY --chmod=0644 site.webcraft /site/site.webcraft");
    if crate::components::has_components(site) {
        let _ = writeln!(
            t,
            "# The folder `components/` must be beside this file too: the files the site's component nodes name, which `serve` reads from the site's folder."
        );
        let _ = writeln!(t, "COPY --chmod=0644 components/ /site/components/");
    }
    let _ = writeln!(t, "USER {USER}");
    let _ = writeln!(t, "VOLUME /data");
    let _ = writeln!(t, "EXPOSE {PORT}");
    // A mirror's id is letters, digits and hyphens, so it needs no escaping.
    let mirror = site.mirror.as_ref().map(|id| format!(", \"--mirror\", \"{id}\"")).unwrap_or_default();
    let _ = writeln!(
        t,
        "ENTRYPOINT [\"webcraft-cli\", \"serve\", \"/site/site.webcraft\", \"--data\", \"/data\", \"--listen\", \"0.0.0.0:{PORT}\"{mirror}]"
    );
    t
}

/// The services `service` sends a message to, other than itself, sorted.
fn peers_of(site: &Site, service: &str) -> BTreeSet<String> {
    let backend = &site.backend;
    let mut out = BTreeSet::new();
    for flow in backend.flows.iter().filter(|f| backend.service_of_flow(&f.id).unwrap_or(SITE_SERVICE) == service) {
        for node in &flow.nodes {
            if let NodeKind::Send { message } = &node.kind
                && let Some(taker) = backend.flow_taking(message)
                && let Some(receiver) = backend.service_of_flow(&taker.id)
                && receiver != service
            {
                out.insert(receiver.to_owned());
            }
        }
    }
    out
}

/// Whether the site has sign-in with another origin, which needs `--public-url`.
fn signs_in(site: &Site) -> bool {
    !site.backend.auth.is_empty()
}

fn compose(site: &Site) -> String {
    let front = site.backend.front_service();
    let mut t = String::new();
    let _ = writeln!(
        t,
        "# Written by WebCraft for the site {}. A Compose file (the Compose specification), read by Docker Compose and by",
        plain(&site.name)
    );
    let _ = writeln!(t, "# Podman Compose: one service for each service of the site, each with its own volume.");
    let _ = writeln!(t, "# Fill in .env (copy .env.example) first. Only the front service publishes a port, on this machine, for your own");
    let _ = writeln!(t, "# TLS proxy to reach: the services talk to each other over this network in plain http, so keep it private.");
    let _ = writeln!(t, "services:");
    for service in &site.backend.services {
        let id = &service.id;
        let is_front = *id == front;
        let _ = writeln!(t, "  {}:", q(id));
        let _ = writeln!(t, "    build:");
        let _ = writeln!(t, "      context: \".\"");
        let _ = writeln!(t, "      dockerfile: \"Containerfile\"");
        let _ = writeln!(t, "    command:");
        let mut command = vec!["--service".to_owned(), id.clone()];
        for peer in peers_of(site, id) {
            command.push("--peer".to_owned());
            command.push(format!("{peer}=http://{peer}:{PORT}"));
        }
        command.push("--private-network".to_owned());
        for word in &command {
            let _ = writeln!(t, "      - {}", q(word));
        }
        if is_front && signs_in(site) {
            let _ = writeln!(t, "      - \"--public-url\"");
            let _ = writeln!(t, "      - \"${{{PUBLIC_URL}:?set {PUBLIC_URL} in .env, like https://example.org}}\"");
        }
        let _ = writeln!(t, "    env_file: \".env\"");
        let _ = writeln!(t, "    volumes:");
        let _ = writeln!(t, "      - {}", q(&format!("{id}-data:/data")));
        let _ = writeln!(t, "    restart: \"unless-stopped\"");
        let _ = writeln!(t, "    read_only: true");
        let _ = writeln!(t, "    tmpfs:");
        let _ = writeln!(t, "      - \"/tmp\"");
        let _ = writeln!(t, "    cap_drop:");
        let _ = writeln!(t, "      - \"ALL\"");
        let _ = writeln!(t, "    security_opt:");
        let _ = writeln!(t, "      - \"no-new-privileges:true\"");
        if is_front {
            let _ = writeln!(t, "    ports:");
            let _ = writeln!(t, "      - \"127.0.0.1:{PORT}:{PORT}\"");
        }
        let _ = writeln!(t, "    labels:");
        let _ = writeln!(t, "      \"org.opencontainers.image.title\": {}", q(&site.name));
    }
    let _ = writeln!(t, "volumes:");
    for service in &site.backend.services {
        let _ = writeln!(t, "  {}: {{}}", q(&format!("{}-data", service.id)));
    }
    t
}

/// The variables `serve` refuses to start without, for this site: the key, and each provider's client id and secret (GitHub's is left
/// out: `serve` can't sign anyone in with it yet), and the public address when people sign in.
pub fn variables(site: &Site) -> Vec<String> {
    let mut out = vec![CLUSTER_KEY.to_owned()];
    if signs_in(site) {
        out.push(PUBLIC_URL.to_owned());
    }
    for p in site.backend.auth.iter().filter(|p| !p.is_local() && !matches!(p.kind, webcraft_model::ProviderKind::Github)) {
        out.push(client_id_variable(&p.id));
        out.push(secret_variable(&p.id));
    }
    out
}

fn env_example(site: &Site) -> String {
    let mut t = String::new();
    let _ = writeln!(t, "# The variables the services of {} read. Copy this file to .env and fill it in. Keep .env private:", plain(&site.name));
    let _ = writeln!(t, "# never commit it or put it in an image. Every value here is empty on purpose.");
    let _ = writeln!(t);
    let _ = writeln!(t, "# The key all the services share, to sign the messages between them. Make one with: openssl rand -base64 48");
    let _ = writeln!(t, "{CLUSTER_KEY}=");
    if signs_in(site) {
        let _ = writeln!(t);
        let _ = writeln!(t, "# The address people reach the site at, with https, like https://example.org. Your TLS proxy answers there;");
        let _ = writeln!(t, "# sign-in providers send people back to it.");
        let _ = writeln!(t, "{PUBLIC_URL}=");
    }
    for p in site.backend.auth.iter().filter(|p| !p.is_local() && !matches!(p.kind, webcraft_model::ProviderKind::Github)) {
        let _ = writeln!(t);
        let _ = writeln!(
            t,
            "# The sign-in provider \"{}\": the client id and the client secret it gave you when you registered this site with it.",
            plain(&p.label).replace('"', "'")
        );
        let _ = writeln!(t, "{}=", client_id_variable(&p.id));
        let _ = writeln!(t, "{}=", secret_variable(&p.id));
    }
    t
}

fn readme() -> String {
    format!(
        "# Running this site in containers

These files run each service of the site in its own container, with the Open Container Initiative's image format and the Compose
specification. They work with Docker and with Podman.

## What to do

1. Put the site file in this folder, named `site.webcraft`. The image is built with it.
2. Copy `.env.example` to `.env`, and fill in every line. Make the key with `openssl rand -base64 48`. Keep `.env` private.
3. Start it: `docker compose up --build`, or `podman compose up --build`.
4. Put a TLS proxy in front of `127.0.0.1:{PORT}`, the one port that is published, and let the proxy answer on your site's address.
5. Back up the volumes. Each service keeps its data in a volume named after it, `<service>-data`.

## Pin what you build from

The `Containerfile` installs WebCraft at one commit (`WEBCRAFT_REV`). If it says `main`, give a commit with
`--build-arg WEBCRAFT_REV=<commit>`, so a later build is the same as this one. Do the same for the images it starts from: pin each to a
digest.

## What this does not do

- **No TLS.** The services talk to each other over plain http on the Compose network. Every message is signed and has a time, but
  anyone who can read that network can read them. Keep it private, and run the services on one machine or over a network you trust.
- **No orchestrator files.** Nothing for Kubernetes or any other orchestrator is written. They can read the image and these documents.
- **No pictures or fonts.** Files the site names, like pictures, are not copied into the image. Add a `COPY` line for them to the
  `Containerfile` if the site uses any.
"
    )
}
