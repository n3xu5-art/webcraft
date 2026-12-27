//! The `webcraft-cli` command line, for scripts, CI and agents: what the editor does, from a shell.
//!
//! - `export [--target html|eleventy|hugo|jekyll|astro|askama|zola|react|solid|vue|svelte|web-components] [--styles plain|tailwind] <SITE.webcraft> <OUT_DIR>` writes a site as HTML and CSS files, or as a project for a template system or a component framework, with semantic classes and a stylesheet or with utility classes (Tailwind).
//! - `export --review [--notes <url>] [--uploads <url>] [--gate <word>] <SITE.webcraft> <OUT_DIR>` writes a review draft: plain pages that carry the site's review marks, with a feedback layer (`review/review.css` and `review/review.js`) that sends a reader's notes to `--notes` or saves them as a file, and puts their files at `--uploads`.
//! - `export … --into <PROJECT> [--dry-run] <SITE.webcraft>` writes into an existing project instead, owning only what WebCraft wrote before (`.webcraft/manifest.json`): a file you changed is left alone with the new version beside it as `<name>.webcraft-new`, nothing is deleted, and `--dry-run` prints what would happen and writes nothing.
//! - `check <SITE.webcraft> [--json] [--strict]` lists the problems a designer should see.
//! - `check <URL> [--external] [--json] [--strict]` checks a live site instead (WC-22a): its pages from its sitemap or its own links (at most 500), each page's status, time, size, `main` landmark and title, its broken links and images, and the certificate. One request at a time, `robots.txt` obeyed, nothing followed off the site unless `--external`.
//! - `rating <SITE.webcraft> [--json]` prints how the site rates (a code like AS24, what it means in words and the part that sets each digit), as the editor's Problems area does. Every digit is decided by checks a machine ran on the catalogue's records and by `check` on the site.
//! - `apply <SITE.webcraft> <COMMANDS.json> [--out FILE] [--page SLUG]` applies edit commands, all or nothing.
//! - `import <FOLDER> <OUT.webcraft> [--json]` reads a folder of HTML files and a stylesheet into a site.
//! - `schema command|file|notes|site-check` prints the JSON Schema of a command, of a site file, of a review draft's notes or of a live-site check's `--json` report.
//! - `publish draft|versions|notes <SITE.webcraft>` uses the host the site names (`host` in the file) and the keychain: `draft` makes a private draft and prints its link, `versions` lists what the host keeps, `notes [--since TIME] [--out DIR]` reads the notes that came back. Going live and putting a version back are not here: only the editor window's confirmed button does those.
//! - `serve <SITE.webcraft> [--listen ADDR] [--data DIR] [--status ADDR [--status-public]] [--public-url URL] [--owner PROVIDER:SUB] [--onion [--print-torrc DIR]] [--service ID [--peer ID=ADDRESS]... [--private-network]]` serves the site's pages and runs its backend flows (WC-13c): forms and requests are checked against the flow's fields before any node runs, rows go to a SQLite file in `--data`, and what `Notify` writes goes to `--data/outbox/`. `--status` opens a second listener that answers `GET /.well-known/webcraft-status` with the operator's JSON status (`docs/status.md`) and nothing else; it is off unless given, and an address that isn't this machine's needs `--status-public`. A site with sign-in providers (WC-24b) signs people in with OpenID Connect: each provider's client id and secret come from `WEBCRAFT_AUTH_<ID>_CLIENT_ID` and `WEBCRAFT_AUTH_<ID>_SECRET` (a missing one is refused at start, naming the variable), and `--public-url https://…` is where providers send people back (needed unless `--listen` is loopback; plain http only on loopback). `--onion` (WC-25b) serves a site with the onion profile as a Tor hidden service: it listens on loopback only, each connection must begin with Tor's PROXY protocol line (`HiddenServiceExportCircuitID haproxy`) or is closed, requests are limited per circuit, no address is kept or logged, and every answer carries `Referrer-Policy: no-referrer`, `X-Frame-Options: DENY` and `Cross-Origin-Opener-Policy: same-origin` beside the page policy and no `Server` header; `--status` must be loopback, and `--status-public` and `--public-url` are refused. `--onion --print-torrc DIR` prints the `torrc` lines for it and starts nothing. `--service ID` (WC-26c) runs one service of a site that lists services, on its own: its flows' requests and message triggers, its database in `--data/services/ID/`, its outbox and dispatcher, and the pages only when it is the front service. A message to a service run elsewhere is POSTed to that peer's `/_webcraft/events` as a signed CloudEvent: `--peer ID=ADDRESS` (https, or http on loopback, or http://….onion under the onion profile) says where, and each service this one sends to needs one. `--private-network` (WC-26d) also allows http to a name with no dot (a container's or a Compose service's, like `http://orders:8080`) or to a private address (RFC 1918, RFC 4193, loopback): a relaxation for a network the operator keeps private, since without TLS that network's readers can read the messages (they stay signed and timestamped); one line in the log says so, and it is refused with the onion profile. `WEBCRAFT_CLUSTER_KEY` (at least 32 bytes, base64) must be set in the environment, is the same in every service, and is never printed or logged. Ctrl+C stops it.
//! - `messages <SITE.webcraft> [--data DIR] list [--json] | retry <ID> | drop <ID>` looks after the messages between services that gave up (WC-26b), in each service's outbox in `--data`, with no server running (if one is, a command waits up to 5 s for the file). `list` prints each dead message's id, service, name, tries and reason, and never its data, which may hold what a visitor sent; `retry` puts one back to be delivered with a fresh 7 days; `drop` deletes one. A message is named by the id `list` printed, or its first 8 or more characters when they name one message.
//! - `people <SITE.webcraft> [--data DIR] list [--json] | grant <ID> <ROLE> | revoke <ID> <ROLE> | forget <ID>` works on the people who signed in to a served site (WC-24c), in `--data`'s `site.db`, with no server running (if one is, a command waits up to 5 s for the file). `list` prints each person's opaque id, name, provider id and roles, and never their `sub` or the issuer; `grant` and `revoke` take one of the site's roles and a person's id as `list` printed it (or the first 8 or more characters, when they name one person); `forget` deletes the person and their sessions, and rows they wrote keep the id, which then names no one. `serve --owner <provider-id>:<sub>` gives that person every role at start, or at their first sign-in if they haven't signed in yet.
//! - `escrow start|next|show|check|export|pay|sign <FOLDER> …` does one person's side of a marketplace's escrow on their own machine (WC-40f, `docs/design.md` §41.8), by asking Monero's own `monero-wallet-rpc`, on test networks only. It never speaks to the marketplace.
//! - `outline read <FILE.opml>` prints an OPML outline as commands for `apply` that add it as a nested list of links (#203f), and says on stderr what it couldn't keep; `outline write <SITE.webcraft> --page SLUG --path 1,0 [--title T] [--out FILE]` writes a list of a page back as OPML 2.0.
//! - `seal check <FILE> [--json]` says whether a file of OpenPGP public keys can be sealed to (WC-35c, `docs/design.md` §27.6), for those who make keys with GnuPG: the checks `serve` makes at the start of a site that seals, by the same code. One line for each key: its fingerprint, and that it can be used and until when, or why not; and whether what is sealed to it is post-quantum (none is yet). A file with a secret key in it is refused, saying to make a new key. It exits 0 only when every key can be used now. Nothing is printed of a key's name or address.
//! - `mcp [--headless]` serves the MCP tools over stdio, to the open WebCraft window (see `webcraft-mcp`).
//!
//! Everything that comes from a file is hostile: sizes are limited, nothing is trusted because it
//! parsed (every command is judged by `webcraft_edit::Document::apply`), and nothing panics.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

mod escrow;
mod folder;
mod run;

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand, ValueEnum};
use webcraft_export::targets::Target;
use webcraft_export::{ReviewOptions, Styles};

/// The `--target` value: one of the ids `Target` names.
fn parse_target(text: &str) -> Result<Target, String> {
    Target::parse(text).ok_or_else(|| {
        let ids: Vec<&str> = Target::ALL.iter().map(|t| t.id()).collect();
        format!("unknown target {text:?}; choose one of {}", ids.join(", "))
    })
}

/// The `--styles` value: one of the ids `Styles` names.
fn parse_styles(text: &str) -> Result<Styles, String> {
    Styles::parse(text).ok_or_else(|| {
        let ids: Vec<&str> = Styles::ALL.iter().map(|s| s.id()).collect();
        format!("unknown styles {text:?}; choose one of {}", ids.join(", "))
    })
}

#[derive(Parser)]
#[command(name = "webcraft-cli", version, about = "Command line tools for WebCraft sites")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
pub enum EscrowAction {
    /// Begin an order: make its folder and an empty wallet in it, and write what the other two need first
    Start {
        /// A new folder for this order alone
        folder: PathBuf,
        /// Which test network. There is no way to name the real one
        #[arg(long, value_enum, default_value = "stagenet")]
        network: escrow::Network,
        /// The Monero node to ask, as ADDRESS:PORT; your own on this machine if you leave it out. Another's learns when you look
        #[arg(long, value_name = "ADDRESS:PORT")]
        node: Option<String>,
        /// Seal nothing, because one of the three types into Monero's command-line wallet. Whoever runs the marketplace can then read what the order's wallet holds
        #[arg(long)]
        by_hand: bool,
    },
    /// Read the other two's messages, and go on to the next step
    Next {
        folder: PathBuf,
        /// Files with their messages, or `-` for what is piped in. The whole of the order's page, copied into a file, will do
        #[arg(required = true)]
        files: Vec<PathBuf>,
    },
    /// Say where the order stands: the message to leave, or the address and what came in
    Show { folder: PathBuf },
    /// Before you pay: check the signature that the mediator or the seller put on the order's address
    Check {
        folder: PathBuf,
        /// Their usual address, from somewhere that isn't the marketplace
        #[arg(long, value_name = "ADDRESS")]
        signer: String,
        #[arg(long, value_name = "SIGNATURE")]
        signature: String,
    },
    /// Before a payment out: write what the one who signs with you needs
    Export {
        folder: PathBuf,
        /// Write a new one, when a wallet said that something is stale. A payment made with the one before is then no use
        #[arg(long)]
        again: bool,
    },
    /// Make the payment of all the order's money, for the other one to sign
    Pay {
        folder: PathBuf,
        /// Files with what the other one's wallet exported, or the order's page
        #[arg(required = true)]
        files: Vec<PathBuf>,
        /// Whom it goes to: an address for all of it, or two of these with shares that make a hundred, as ADDRESS=60
        #[arg(long, required = true, value_name = "ADDRESS[=SHARE]", value_parser = escrow::share)]
        to: Vec<escrow::Share>,
    },
    /// Say what a payment does and, with --to, sign it and send it if it pays that address everything and nobody else anything
    Sign {
        folder: PathBuf,
        /// Files with the payment and with what the other one's wallet exported, or the order's page
        #[arg(required = true)]
        files: Vec<PathBuf>,
        /// Whom it has to go to, as in `pay`
        #[arg(long, value_name = "ADDRESS[=SHARE]", value_parser = escrow::share)]
        to: Vec<escrow::Share>,
    },
}

#[derive(Clone, Copy, ValueEnum)]
pub enum Which {
    /// The schema of one edit command (apply reads an array of them)
    Command,
    /// The schema of a .webcraft file
    File,
    /// The schema of the notes a review draft sends back or saves
    Notes,
    /// The schema of the JSON a live-site check (`check <URL> --json`) prints
    SiteCheck,
}

#[derive(Clone, Copy, ValueEnum)]
pub enum PublishAction {
    /// Make a private draft with the review layer and print its link
    Draft,
    /// List the versions the host keeps, the live one marked
    Versions,
    /// Read the notes readers sent back
    Notes,
}

#[derive(Subcommand)]
pub enum PeopleAction {
    /// One line a person: the opaque id, the name, the provider id and the roles. Never their `sub` or the issuer's address
    List {
        /// Print a JSON array of {id, name, provider, roles} instead
        #[arg(long)]
        json: bool,
    },
    /// Give a person one of the site's roles. Takes effect on their next request
    Grant {
        /// A person's id as `list` printed it, or its first 8 or more characters when they name one person
        id: String,
        /// One of the site's roles
        role: String,
    },
    /// Take one of the site's roles from a person. Takes effect on their next request
    Revoke {
        /// A person's id as `list` printed it, or its first 8 or more characters when they name one person
        id: String,
        /// One of the site's roles
        role: String,
    },
    /// Make a code that lets one name make a local account (works once, for 7 days). Prints the code to hand to that person
    Add {
        /// The name the account will have: 3 to 32 of a to z, 0 to 9, _ and -
        name: String,
        /// A site role the account is given when it is made (one of the site's roles; repeat for more)
        #[arg(long = "role", value_name = "ROLE")]
        roles: Vec<String>,
    },
    /// Make a code that lets anyone make a local account, on a site whose sign-up is by invite (works once, for 7 days)
    Invite,
    /// Delete a person and their sessions. Rows they wrote keep their id, which then names no one
    Forget {
        /// A person's id as `list` printed it, or its first 8 or more characters when they name one person
        id: String,
    },
}

#[derive(Subcommand)]
pub enum RowsAction {
    /// Save every row, with a first line of names. It holds what the site knows about people, and isn't encrypted
    Export {
        /// The collection
        collection: String,
        /// The file to make, which must not be there. Without it the rows are printed
        #[arg(long, value_name = "FILE")]
        out: Option<PathBuf>,
    },
    /// Bring in the rows of a file whose first line names the collection's fields. A line with the id of a row changes that row, in the columns the file has; any other is a new row. If a line can't be taken, it says which and why, and nothing is brought in
    Import {
        /// The collection
        collection: String,
        /// The CSV file, in UTF-8
        file: PathBuf,
        /// Bring in the lines that can be, and leave out the others
        #[arg(long)]
        partly: bool,
        /// Only say what would happen
        #[arg(long = "try")]
        only_try: bool,
    },
}

#[derive(Subcommand)]
pub enum ParcelAction {
    /// Make a parcel in a new folder. Each --need is make-keys=LIST (a key and a spare for seal/LIST.pub.asc), check-keys=LIST (a test message sealed to LIST's keys now, which the keys held offline must open) or open-tips=LIST:COLLECTION.FIELD[:before=ID] (the newest 256 sealed values of that field, or the 256 older than the row ID, to be read on the offline machine)
    Make {
        /// The .webcraft file of the site
        site: PathBuf,
        /// The folder the site is served with (its seal/ holds the keys)
        #[arg(long, default_value = "./webcraft-data", value_name = "DIR")]
        data: PathBuf,
        /// make-keys=LIST, check-keys=LIST or open-tips=LIST:COLLECTION.FIELD[:before=ID]; give as many as are needed, in order
        #[arg(long = "need", value_name = "KIND=WHAT", required = true)]
        needs: Vec<String>,
        /// The folder to make, like tips.parcel; it must not be there
        out: PathBuf,
    },
    /// Take back what a parcel brought, by this data folder's record of it: checks are read, and new keys are put in seal/ (the old file kept) once --accept names each of them. Nothing else in it is used, and once all of it is settled it can't be taken again
    Take {
        /// The parcel's folder
        parcel: PathBuf,
        /// The folder the site is served with
        #[arg(long, default_value = "./webcraft-data", value_name = "DIR")]
        data: PathBuf,
        /// A fingerprint of new keys that you compared with what WebCraft Offline showed, and that is the same. Give one for each new key; without all of them, new keys are shown and not put in place
        #[arg(long = "accept", value_name = "FINGERPRINT")]
        accept: Vec<String>,
    },
}

#[derive(Subcommand)]
pub enum SealAction {
    /// Read a file of public keys as `serve` would read `seal/<list>.pub.asc`, and say of each key whether it can be used now and why not. Exits 1 unless every key can
    Check {
        /// The file of public keys (`gpg --armor --export` writes one): 1 to 8 of them, and nothing else
        file: PathBuf,
        /// Print a JSON array of {fingerprint, usable, post_quantum, ends, reason}, as the status's `sealing` gives each key
        #[arg(long)]
        json: bool,
    },
}

#[derive(Subcommand)]
pub enum OutlineAction {
    /// Print an OPML file (a podcast app's subscriptions, or any outline) as commands for `apply` that add it as a nested list at the
    /// top of a page, and say on stderr what it couldn't keep. Nothing it names is fetched
    Read {
        /// The .opml file: at most [limits.import] outline_bytes (4 MiB unless set)
        file: PathBuf,
    },
    /// Print the list at --path on --page as an OPML 2.0 file, or write it to --out
    Write {
        /// The site file
        site: PathBuf,
        /// The page's slug
        #[arg(long)]
        page: String,
        /// The list's path on the page: the index of each element among its siblings from the body down, such as 1,0
        #[arg(long, value_delimiter = ',', required = true)]
        path: Vec<usize>,
        /// The outline's title; the page's title unless given
        #[arg(long)]
        title: Option<String>,
        /// Write the outline to this file instead of printing it
        #[arg(long)]
        out: Option<PathBuf>,
    },
}

#[derive(Subcommand)]
pub enum MessagesAction {
    /// One line a message that gave up: its id, the service, the message's name, the tries and why. Never the message's data
    List {
        /// Print a JSON array of {id, service, message, attempts, reason} instead
        #[arg(long)]
        json: bool,
    },
    /// Put a dead message back to be delivered, with a fresh 7 days. A running server takes it at its next look (within 5 seconds)
    Retry {
        /// A message's id as `list` printed it, or its first 8 or more characters when they name one message
        id: String,
    },
    /// Delete a dead message. It can't be undone
    Drop {
        /// A message's id as `list` printed it, or its first 8 or more characters when they name one message
        id: String,
    },
}

#[derive(Subcommand)]
enum Command {
    /// Write a site as HTML and CSS files, or as a project for a template system or a component framework
    Export {
        /// What to write: html (the default), eleventy, hugo, jekyll, astro, askama, zola, react, solid, vue, svelte or web-components
        #[arg(long, default_value = "html", value_parser = parse_target)]
        target: Target,
        /// How classes are written: plain (semantic classes and a stylesheet, the default) or tailwind (utility classes and a Tailwind build)
        #[arg(long, default_value = "plain", value_parser = parse_styles)]
        styles: Styles,
        /// Write into an existing project, keeping what you changed there: only files WebCraft wrote before and nobody has changed are rewritten, anything else gets the new version beside it as <name>.webcraft-new, and nothing is deleted (see .webcraft/manifest.json)
        #[arg(long, value_name = "PROJECT", conflicts_with = "out_dir")]
        into: Option<PathBuf>,
        /// With --into: print what would be written and written beside, and write nothing
        #[arg(long, conflicts_with = "out_dir")]
        dry_run: bool,
        /// Write a review draft instead: plain pages that carry the site's review marks, with a feedback layer for
        /// a client to fill blanks, answer questions, comment and add photos, and send the notes back (or save them
        /// as a file). Questions for the client are kept in the draft
        #[arg(long, conflicts_with_all = ["into", "dry_run", "target", "styles"])]
        review: bool,
        /// With --review: where the draft posts the notes (an https address, an http address on localhost or 127.0.0.1, or a path on the draft's own site like /_n3xu5/notes). Left out, the draft saves the notes as a file to email
        #[arg(long, requires = "review", value_name = "URL")]
        notes: Option<String>,
        /// With --review and --notes: where the draft puts a file the reader adds (same kinds of address)
        #[arg(long, requires = "notes", value_name = "URL")]
        uploads: Option<String>,
        /// With --review: a shared word the draft asks for before it shows. A door, not a lock: the word is in the page
        #[arg(long, requires = "review", value_name = "WORD")]
        gate: Option<String>,
        /// Write this mirror of the site instead of the site itself: the id of one of its mirrors
        #[arg(long, value_name = "ID")]
        mirror: Option<String>,
        /// The .webcraft file to read
        site: PathBuf,
        /// The folder to write into; it is created if it does not exist
        #[arg(required_unless_present = "into")]
        out_dir: Option<PathBuf>,
    },
    /// List what a designer should look at in a site, one sentence a line; given an http or https address, check that live site instead
    Check {
        /// The .webcraft file to read, or the address of a live site (http:// or https://)
        site: String,
        /// Print JSON instead: for a file an array of {page, path, problem}, for a live site the report `schema site-check` describes
        #[arg(long)]
        json: bool,
        /// Exit 1 when there are any problems
        #[arg(long)]
        strict: bool,
        /// With a live site: also check links and images on other sites (they are never crawled)
        #[arg(long)]
        external: bool,
    },
    /// Say how a site rates: its code, what the code means and the part that sets each digit
    Rating {
        /// The .webcraft file to read
        site: PathBuf,
        /// Print a JSON object instead
        #[arg(long)]
        json: bool,
    },
    /// Apply an array of edit commands to a site, in order, all or nothing
    Apply {
        /// The .webcraft file to read
        site: PathBuf,
        /// A JSON file holding an array of commands (see `schema command`)
        commands: PathBuf,
        /// Write here instead of over the site file
        #[arg(long)]
        out: Option<PathBuf>,
        /// The page element commands act on, by its slug (default: the first page)
        #[arg(long)]
        page: Option<String>,
    },
    /// Read a folder of .html files and a style.css into a new site file, and say what was not kept
    Import {
        /// The folder of the site
        folder: PathBuf,
        /// The .webcraft file to write; it must not exist
        out: PathBuf,
        /// Print the report as JSON
        #[arg(long)]
        json: bool,
    },
    /// Print a JSON Schema
    Schema {
        /// Which one
        which: Which,
    },
    /// Make drafts, list versions and read notes on the host a site names. Going live is the editor window's: it asks first
    Publish {
        /// What to do
        action: PublishAction,
        /// The .webcraft file whose host to use
        site: PathBuf,
        /// With notes: only snapshots stored after this time (RFC 3339)
        #[arg(long, value_name = "TIME")]
        since: Option<String>,
        /// With notes: write each snapshot into this folder as <id>.json, never over a file that is there
        #[arg(long, value_name = "DIR")]
        out: Option<PathBuf>,
    },
    /// Serve a site: its pages and files, and its backend flows (forms and requests in, SQLite in --data, a Notify writes to --data/outbox). Ctrl+C stops it
    Serve {
        /// The .webcraft file to serve; the files its pages name (pictures, fonts) are read from the folder it is in
        site: PathBuf,
        /// The address to listen on. There is no TLS: beyond this machine, put something that has it in front
        #[arg(long, default_value = "127.0.0.1:8080", value_name = "ADDR")]
        listen: std::net::SocketAddr,
        /// Where the database and the outbox are kept; made if it isn't there
        #[arg(long, default_value = "./webcraft-data", value_name = "DIR")]
        data: PathBuf,
        /// Also answer the operator's status (counts only, as JSON, at /.well-known/webcraft-status) on this address; off unless given. Anyone who can reach it can read it, so use a loopback address like 127.0.0.1:8081
        #[arg(long, value_name = "ADDR")]
        status: Option<std::net::SocketAddr>,
        /// Allow --status to be an address beyond this machine; the status has no password, so who can reach the port can read it
        #[arg(long, requires = "status")]
        status_public: bool,
        /// The address people reach the site at, like https://example.org: where sign-in providers send them back. Needed when the site has sign-in providers, unless --listen is a loopback address (then http://ADDR is assumed). Must be https unless it is loopback. Each provider's client id and secret are read from WEBCRAFT_AUTH_<ID>_CLIENT_ID and WEBCRAFT_AUTH_<ID>_SECRET
        #[arg(long, value_name = "URL")]
        public_url: Option<String>,
        /// Give this person every role of the site: <provider-id>:<sub>, the id of one of the site's sign-in providers and their `sub` there. Applied at start if they have signed in before, otherwise at their first sign-in, so a new site isn't left with nobody able to moderate. Can be given more than once. Their `sub` is never printed or logged
        #[arg(long, value_name = "PROVIDER:SUB")]
        owner: Vec<String>,
        /// Serve as a Tor onion service (the site must have the onion profile, and one with it is served only with this): connections must begin with Tor's PROXY protocol line, which carries a circuit id, and requests are limited per circuit; no address is kept. --listen and --status must be loopback; --status-public and --public-url are refused. See --print-torrc
        #[arg(long)]
        onion: bool,
        /// With --onion: print the lines to add to Tor's torrc for a hidden service whose keys Tor keeps in DIR (an absolute folder), each with a comment, and start nothing
        #[arg(long, value_name = "DIR", requires = "onion")]
        print_torrc: Option<PathBuf>,
        /// Run only this service of the site (its request triggers, its message triggers, its own database in --data/services/<id>/, its outbox and dispatcher); pages and files are served only by the front service. Needs the environment variable WEBCRAFT_CLUSTER_KEY: at least 32 random bytes in base64 (`openssl rand -base64 32`), the same in every service, never printed. Without --service every service runs in this process, with no key and no peers
        #[arg(long, value_name = "ID")]
        service: Option<String>,
        /// With --service: where another service is, as <service-id>=<address>, like orders=https://orders.example.org. https, or http on this machine (loopback), or http://….onion under the onion profile. Give one for each service this one sends messages to; can be given more than once
        #[arg(long, value_name = "ID=ADDRESS", requires = "service")]
        peer: Vec<String>,
        /// With --service: also allow a --peer over plain http:// to a name with no dot (a container or Compose service, like http://orders:8080) or a private address (10/8, 172.16/12, 192.168/16, fc00::/7, loopback). Messages stay signed and timestamped, but without TLS anyone who can read that network can read them: use it only inside a network you keep private. One line in the log says so at start. Refused with the onion profile
        #[arg(long, requires = "service")]
        private_network: bool,
        /// Serve this mirror of the site instead of the site itself: the id of one of its mirrors. Each version is a server of its own; give two the same --data to share their rows (and their risks), or a folder each to keep them apart
        #[arg(long, value_name = "ID")]
        mirror: Option<String>,
        /// Print the limits this server would keep to, as a limits.toml with every key explained (today's values, or what --data/limits.toml sets), and start nothing. Copy it to --data/limits.toml and change what you like; 0 is no limit
        #[arg(long)]
        print_limits: bool,
        /// Send one "test alert from <site name>" through each channel set up in --data/alerts.toml (an ntfy topic, the mail folder), say what came of each, and start nothing. Exits with 1 if any failed
        #[arg(long)]
        alerts_test: bool,
    },
    /// List, grant roles to, revoke roles from and forget the people who signed in to a served site, working on the data folder with no server running (one that is running makes a command wait up to 5 seconds)
    People {
        /// The .webcraft file whose roles are the ones that can be granted
        site: PathBuf,
        /// The folder the site is served with (its site.db holds the people)
        #[arg(long, default_value = "./webcraft-data", value_name = "DIR")]
        data: PathBuf,
        /// The mirror whose people these are, when it has its own ways to sign in
        #[arg(long, value_name = "ID")]
        mirror: Option<String>,
        #[command(subcommand)]
        action: PeopleAction,
    },
    /// Save a collection's rows as a file any spreadsheet opens (CSV), and bring rows in from one (WC-38f). A server may be running: it waits while rows come in
    Rows {
        /// The .webcraft file whose collection it is
        site: PathBuf,
        /// The folder the site is served with (its site.db holds the rows)
        #[arg(long, default_value = "./webcraft-data", value_name = "DIR")]
        data: PathBuf,
        #[command(subcommand)]
        action: RowsAction,
    },
    /// Read the pages of the sites that a collection lists, so that a search on the site finds them (WC-44). It reads slowly, does as each site's robots.txt says, keeps no page that asks not to be kept, and removes the pages that are gone or whose site isn't listed any more. Run it by hand or from the machine's own timer; a server may be running
    Gather {
        /// The .webcraft file of the site with the search
        site: PathBuf,
        /// The collection the pages go in: its field `site` refers to the collection that lists the sites
        pages: String,
        /// The folder the site is served with (its site.db holds the rows)
        #[arg(long, default_value = "./webcraft-data", value_name = "DIR")]
        data: PathBuf,
        /// The most pages asked of one site
        #[arg(long, default_value_t = 200, value_name = "N")]
        most: usize,
        /// The least number of seconds between two requests; a site can ask for longer
        #[arg(long, default_value_t = 2.0, value_name = "SECONDS")]
        wait: f64,
        /// Your page about this search, sent to each site so that the people who run it can find out who is reading and how to be left out
        #[arg(long, value_name = "URL")]
        about: Option<String>,
        /// Also read sites on this machine and its network. Anyone who can search will then read what they say
        #[arg(long)]
        near: bool,
    },
    /// List, retry and drop the messages between services that gave up (WC-26b), working on the data folder with no server running (one that is running makes a command wait up to 5 seconds)
    Messages {
        /// The .webcraft file whose services say where each outbox is
        site: PathBuf,
        /// The folder the site is served with (each service's site.db is in it, or in services/<id>/)
        #[arg(long, default_value = "./webcraft-data", value_name = "DIR")]
        data: PathBuf,
        #[command(subcommand)]
        action: MessagesAction,
    },
    /// Make or take back a parcel for the offline machine (docs/design.md section 28): a folder of needs that the sidecar, WebCraft Offline, works through, and that brings back only public keys and answers
    Parcel {
        #[command(subcommand)]
        action: ParcelAction,
    },
    /// Do your side of a marketplace's escrow on your own machine, with Monero's own wallet and test coins only (docs/design.md section 41.8): make an order's wallet with the other two, see what came in, and look at a payment before you sign it. It never speaks to the marketplace: you carry the text
    Escrow {
        #[command(subcommand)]
        action: EscrowAction,
    },
    /// Read an OPML outline as a nested list, or write a list of a page as one (#203f, docs/design.md section 37.5)
    Outline {
        #[command(subcommand)]
        action: OutlineAction,
    },
    /// Say whether a file of OpenPGP public keys can be sealed to (WC-35c), with the checks `serve` makes at the start
    Seal {
        #[command(subcommand)]
        action: SealAction,
    },
    /// Print every English string the editor shows as a webcraft.tsv for a translator to fill in (docs/design.md section 31), or,
    /// with --compare, what a translation file has that the editor no longer shows and what it is missing
    Strings {
        /// A webcraft.tsv to compare with the strings the editor has now; exits 1 when a row is gone or a line can't be read
        #[arg(long, value_name = "FILE")]
        compare: Option<PathBuf>,
        /// Print the comparison as JSON
        #[arg(long, requires = "compare")]
        json: bool,
    },
    /// Serve MCP over stdio: the tools of the site open in the WebCraft window, for an AI agent
    Mcp {
        /// Don't look for the window: answer every call with a sentence saying it is needed
        #[arg(long)]
        headless: bool,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    // The person's limits against hostile files and hosts (`[limits]` in the app's settings, design §38).
    webcraft_mcp::install_app_limits();
    let result = match cli.command {
        Command::Export { target, styles, into, dry_run, review, notes, uploads, gate, mirror, site, out_dir } => match (into, out_dir) {
            (Some(project), _) => run::export_into(&site, &project, target, styles, dry_run, mirror.as_deref()),
            (None, Some(out_dir)) if review => run::export_review(&site, &out_dir, ReviewOptions { gate, notes, uploads }, mirror.as_deref()),
            (None, Some(out_dir)) => run::export(&site, &out_dir, target, styles, mirror.as_deref()),
            (None, None) => Err("give a folder to write into, or --into a project".to_owned()),
        },
        Command::Check { site, json, strict, external } => {
            if site.starts_with("http://") || site.starts_with("https://") {
                run::check_live(&site, json, strict, external)
            } else if external {
                Err("--external is for checking a live site: give an http or https address".to_owned())
            } else {
                run::check(&PathBuf::from(site), json, strict)
            }
        }
        Command::Rating { site, json } => run::rating(&site, json),
        Command::Apply { site, commands, out, page } => run::apply(&site, &commands, out.as_deref(), page.as_deref()),
        Command::Import { folder, out, json } => run::import(&folder, &out, json),
        Command::Schema { which } => run::schema(which),
        Command::Publish { action, site, since, out } => run::publish(action, &site, since.as_deref(), out.as_deref()),
        Command::Serve {
            site,
            listen,
            data,
            status,
            status_public,
            public_url,
            owner,
            onion,
            print_torrc,
            service,
            peer,
            private_network,
            mirror,
            print_limits,
            alerts_test,
        } => match print_torrc {
            Some(dir) => run::print_torrc(&dir, listen),
            None if print_limits => run::print_limits(&data),
            None if alerts_test => run::alerts_test(&site, &data, onion, mirror.as_deref()),
            None => {
                run::serve(&site, listen, &data, status, status_public, public_url, &owner, onion, service, &peer, private_network, mirror.as_deref())
            }
        },
        Command::People { site, data, mirror, action } => run::people(&site, &data, action, mirror.as_deref()),
        Command::Rows { site, data, action } => run::rows(&site, &data, action),
        Command::Gather { site, pages, data, most, wait, about, near } => run::gather(&site, &data, &pages, most, wait, about, near),
        Command::Messages { site, data, action } => run::messages(&site, &data, action),
        Command::Parcel { action } => run::parcel(action),
        Command::Escrow { action } => escrow::run(action),
        Command::Outline { action } => run::outline(action),
        Command::Seal { action: SealAction::Check { file, json } } => run::seal_check(&file, json),
        Command::Strings { compare, json } => run::strings(compare.as_deref(), json),
        Command::Mcp { headless } => run::mcp(headless),
    };
    match result {
        Ok(code) => code,
        Err(message) => {
            eprintln!("webcraft-cli: {message}");
            ExitCode::from(1)
        }
    }
}
