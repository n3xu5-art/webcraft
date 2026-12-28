//! Components in the model (WC-27a, `docs/design.md` §23): a node that is a WebAssembly component, kept as a file in the site's folder
//! and named by [`crate::NodeKind::Component`]. There is no runtime here: this is what the site file says about a component, what is
//! granted to it ([`Grants`]), and the rules that judge both ([`component_ok`], run by [`crate::backend_ok`]):
//!
//! - `file` is `components/<name>.wasm`, with `<name>` named as a collection is, and no other path;
//! - `sha256` is 64 lower case hexadecimal characters: the exact bytes the designer accepted;
//! - at most [`MAX_COMPONENT_FIELDS`] inputs and as many outputs, named and kinded as fields are, with no `list` of `list`;
//! - every `read` and `write` names a collection of the flow's own service (§22), once;
//! - every `http` entry is an `https://` origin: a host and an optional port, no path, query or user info, and not a loopback, private
//!   or link-local address written as numbers; at most [`MAX_HTTP_GRANTS`] of them, and none under the onion profile;
//! - at most [`MAX_COMPONENTS`] component nodes in a site.
//!
//! Capabilities are granted, never assumed (§23.1), and only the designer grants them: no command an agent can send sets a grant.

use std::collections::BTreeSet;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use serde::{Deserialize, Serialize};

use crate::backend::{fields_ok, name_ok, no_pictures, none_sealed};
use crate::{Backend, NodeKind, Profile};

/// The most component nodes a site has.
pub const MAX_COMPONENTS: usize = 64;
/// The most inputs, and the most outputs, a component declares.
pub const MAX_COMPONENT_FIELDS: usize = 32;
/// The most `http` origins a component is granted.
pub const MAX_HTTP_GRANTS: usize = 16;
/// The largest a component file is, in bytes (16 MiB). Export refuses a larger one.
pub const MAX_COMPONENT_BYTES: u64 = 16 * 1024 * 1024;
/// The folder of a site, and of an export, that holds the component files.
pub const COMPONENT_DIR: &str = "components";
/// What a component file's name ends with.
pub const COMPONENT_EXT: &str = ".wasm";

/// What a component is allowed to reach (`docs/design.md` §23.1). Nothing is allowed unless it is listed here: no file system, no
/// sockets, no environment, no secrets, no other component. Each list is left out of the file when empty.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Grants {
    /// Collections it may read, by name.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub read: Vec<String>,
    /// Collections it may change, by name.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub write: Vec<String>,
    /// `https://` origins it may send requests to.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub http: Vec<String>,
}

impl Grants {
    /// Whether nothing is granted.
    pub fn is_empty(&self) -> bool {
        self.read.is_empty() && self.write.is_empty() && self.http.is_empty()
    }

    /// The grants in words, for the designer and for a rating's explanation: "can read Orders; can change Orders and Notes; can send
    /// requests to https://api.example.org". Nothing granted is "has no grants".
    pub fn words(&self) -> String {
        let list = |items: &[String]| match items {
            [] => String::new(),
            [one] => one.clone(),
            [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
        };
        let mut parts: Vec<String> = Vec::new();
        if !self.read.is_empty() {
            parts.push(format!("can read {}", list(&self.read)));
        }
        if !self.write.is_empty() {
            parts.push(format!("can change {}", list(&self.write)));
        }
        if !self.http.is_empty() {
            parts.push(format!("can send requests to {}", list(&self.http)));
        }
        if parts.is_empty() { "has no grants".to_owned() } else { parts.join("; ") }
    }
}

/// The file a component named `name` is kept in: `components/<name>.wasm`.
pub fn component_path(name: &str) -> String {
    format!("{COMPONENT_DIR}/{name}{COMPONENT_EXT}")
}

/// The name in `file` (`components/<name>.wasm`), or why the file isn't one (a sentence).
pub fn component_name(file: &str) -> Result<&str, String> {
    let name = file
        .strip_prefix(COMPONENT_DIR)
        .and_then(|rest| rest.strip_prefix('/'))
        .and_then(|rest| rest.strip_suffix(COMPONENT_EXT))
        .ok_or_else(|| format!("the component file {file:?} must be {COMPONENT_DIR}/<name>{COMPONENT_EXT}, and no other path"))?;
    name_ok("component file name", name).map_err(|why| format!("the component file {file:?}: {why}"))?;
    Ok(name)
}

/// Whether `text` is a SHA-256 written as 64 lower case hexadecimal characters.
pub fn sha256_ok(text: &str) -> Result<(), String> {
    if text.len() == 64 && text.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
        Ok(())
    } else {
        Err(format!("the hash {text:?} must be 64 lower case hexadecimal characters (a SHA-256)"))
    }
}

/// Whether `ip` is an address of the internet at large: not this machine, a private network, or a range kept for something else.
pub fn is_public(ip: IpAddr) -> bool {
    match ip.to_canonical() {
        IpAddr::V4(v4) => {
            let [a, b, c, _] = v4.octets();
            let shared = (a == 100 && (64..128).contains(&b)) || (a == 198 && (18..20).contains(&b)) || (a, b, c) == (192, 0, 0);
            !(a == 0 || a >= 224 || shared || v4.is_private() || v4.is_loopback() || v4.is_link_local() || v4.is_documentation())
        }
        // 2000::/3 is all that is handed out, less what is for examples and what holds an IPv4 address in it.
        IpAddr::V6(v6) => {
            let [a, b, ..] = v6.segments();
            (0x2000..0x4000).contains(&a) && (a, b) != (0x2001, 0xdb8) && (a, b) != (0x2001, 0) && a != 0x2002
        }
    }
}

/// Whether `origin` can be an `http` grant, or why not (a sentence): `https://host` or `https://host:port`, in lower case, with no
/// path (not even a final `/`), query, fragment or user info, and not a loopback, private or link-local address written as numbers.
/// A name that *resolves* to such an address is the runtime's to refuse (WC-27c).
pub fn origin_ok(origin: &str) -> Result<(), String> {
    let bad = |why: &str| Err(format!("the origin {origin:?} {why}"));
    let Some(rest) = origin.strip_prefix("https://") else {
        return bad("must start with https://");
    };
    if rest.is_empty() || rest.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return bad("must be https:// and a host, with no spaces");
    }
    if rest.contains(['/', '?', '#', '\\']) {
        return bad("must be only a scheme, a host and an optional port: no path, query or fragment");
    }
    if rest.contains('@') {
        return bad("must not hold a user name or password");
    }
    let (host, port) = if let Some(inner) = rest.strip_prefix('[') {
        let Some((inside, after)) = inner.split_once(']') else {
            return bad("has an address in [ ] that isn't closed");
        };
        // Anything after the `]` that isn't `:port` is handed on as a "port" that fails the digit check below.
        (format!("[{inside}]"), if after.is_empty() { None } else { Some(after.strip_prefix(':').unwrap_or("?")) })
    } else {
        match rest.split_once(':') {
            Some((h, p)) => (h.to_owned(), Some(p)),
            None => (rest.to_owned(), None),
        }
    };
    if let Some(port) = port
        && (port.is_empty() || port.len() > 5 || !port.bytes().all(|b| b.is_ascii_digit()) || port.parse::<u16>().ok().is_none_or(|p| p == 0))
    {
        return bad("has a port that isn't a number from 1 to 65535");
    }
    if let Some(inner) = host.strip_prefix('[').and_then(|h| h.strip_suffix(']')) {
        return match inner.parse::<Ipv6Addr>() {
            Ok(ip) if !is_public(IpAddr::V6(ip)) => bad("is a loopback, private or link-local address, which a component may not reach"),
            Ok(_) => Ok(()),
            Err(_) => bad("has an address in [ ] that isn't an IPv6 address"),
        };
    }
    if host.is_empty() || host.len() > 253 {
        return bad("needs a host of 1 to 253 characters");
    }
    if host.chars().any(|c| c.is_ascii_uppercase()) {
        return bad("must be written in lower case");
    }
    if !host.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'.') {
        return bad("has a host that uses anything but a-z, 0-9, - and . (write an international name as its xn-- form)");
    }
    let labels: Vec<&str> = host.split('.').collect();
    if labels.iter().any(|l| l.is_empty() || l.len() > 63 || l.starts_with('-') || l.ends_with('-')) {
        return bad("has a host with an empty or badly formed part between dots");
    }
    if let Ok(ip) = host.parse::<Ipv4Addr>() {
        return if !is_public(IpAddr::V4(ip)) {
            bad("is a loopback, private or link-local address, which a component may not reach")
        } else {
            Ok(())
        };
    }
    // A name's last part is never a number, so one that begins with a digit is an address in a form a resolver may read as one
    // (`2130706433`, `0x7f.1`): refused, since it can't be told apart from a private address here.
    if labels.last().is_some_and(|l| l.starts_with(|c: char| c.is_ascii_digit())) {
        return bad("looks like an address written in an unusual way; write a name, or the address as four numbers");
    }
    if host == "localhost" || host.ends_with(".localhost") {
        return bad("is this machine, which a component may not reach");
    }
    Ok(())
}

/// Judges one component node of the flow `flow` of `backend`, under `profile`: `kind` is its [`NodeKind::Component`] (any other kind
/// is `Ok`). The sentence for the first break; the caller adds the node and flow. The declared fields are judged by the backend's own
/// rule for a field list, so a component's are named and kinded as any node's are.
pub(crate) fn component_ok(backend: &Backend, flow: &str, profile: Profile, kind: &NodeKind) -> Result<(), String> {
    let NodeKind::Component { file, sha256, inputs, outputs, grants } = kind else {
        return Ok(());
    };
    component_name(file)?;
    sha256_ok(sha256)?;
    for (what, list) in [("inputs", inputs), ("outputs", outputs)] {
        if list.len() > MAX_COMPONENT_FIELDS {
            return Err(format!("a component declares at most {MAX_COMPONENT_FIELDS} {what}, not {}", list.len()));
        }
        fields_ok(list, backend).map_err(|why| format!("its {what}: {why}"))?;
        no_pictures(list, "a component can't be given or make")?;
    }
    none_sealed(outputs, "a component can't make")?;
    let mine = backend.service_of_flow(flow);
    for (what, list) in [("read", &grants.read), ("write", &grants.write)] {
        let mut seen = BTreeSet::new();
        for name in list {
            if backend.collection(name).is_none() {
                return Err(format!("it is granted {what} access to {name:?}, which isn't a collection of the site"));
            }
            let theirs = backend.service_of_collection(name);
            if mine != theirs {
                return Err(format!(
                    "it is granted {what} access to {name:?}, which is in the service {:?}; a component reaches only its own flow's service, {:?}",
                    theirs.unwrap_or_default(),
                    mine.unwrap_or_default()
                ));
            }
            if !seen.insert(name.as_str()) {
                return Err(format!("it is granted {what} access to {name:?} twice"));
            }
        }
    }
    if grants.http.len() > MAX_HTTP_GRANTS {
        return Err(format!("a component is granted at most {MAX_HTTP_GRANTS} origins, not {}", grants.http.len()));
    }
    if profile == Profile::Onion && !grants.http.is_empty() {
        return Err("a site held to the onion profile can't grant a component any http origin: it would reach the clearnet".to_owned());
    }
    let mut seen = BTreeSet::new();
    for origin in &grants.http {
        origin_ok(origin)?;
        if !seen.insert(origin.as_str()) {
            return Err(format!("the origin {origin:?} is granted twice"));
        }
    }
    Ok(())
}
