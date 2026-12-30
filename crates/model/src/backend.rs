//! The backend as data (WC-13b1, `docs/design.md` §18): **collections** of typed fields, and **flows**, each a trigger and
//! a graph of nodes. Both views of WC-13d and every agent edit this one structure; `serve` (WC-13c) runs it, and export
//! writes OpenAPI, JSON Schema and SQL from it.
//!
//! What the types make impossible they do: a field kind is one of a fixed set, a node's configuration is its kind's own,
//! a wire is a node and an output, a branch is a named [`Port`]. What is left is judged here, once, for every site that is
//! read, edited or exported ([`backend_ok`]):
//!
//! - **Limits:** at most [`MAX_COLLECTIONS`] collections, [`MAX_FIELDS`] fields each, [`MAX_FLOWS`] flows,
//!   [`MAX_NODES`] nodes a flow; names and ids are `[a-z][a-z0-9_]{0,31}`.
//! - **Names:** collections, flows, and the nodes of a flow are each unique; a field is never called `id` (the row's own
//!   id) and a node is never called `trigger` (the name a flow's request values are wired from).
//! - **Fields:** a text has a length between 1 and its cap, a choice 1 to 64 options, a number's smallest is at most its
//!   largest, a `Ref` names a collection that exists, a list is of one thing that is not itself a list.
//! - **Sign-in** (WC-24a, [`auth_ok`], run first): providers, roles and every `access` ([`crate::Access`]); see `auth.rs`.
//! - **`next` is acyclic** except through a `ForEach`: take away every `each` edge and what is left has no cycle, so a
//!   loop is a `ForEach` and nothing else.
//! - **Every wire's kinds match** ([`assignable`]): a node's output is wired only to an input of a kind it can fill, a
//!   literal only to a kind it is a value of ([`literal_ok`]); wires between data are acyclic; an input a node doesn't
//!   have is refused. An input left unwired is not refused: a flow is part-way through while it is built.
//! - **A form names a flow** (`form.flow`) that exists and is triggered by a form ([`form_flows_ok`], run by export and serve,
//!   a problem while editing so the two can be made in any order); the flow's trigger fields are the form's controls
//!   ([`trigger_fields`]), so those controls must be named as fields are.
//! - **Services** (WC-26a, `docs/design.md` §22): at most [`MAX_SERVICES`], each a name; when there are any, every collection and flow
//!   is in exactly one; a `Store`, `Get` or `List` uses only its own flow's service's collections; a `Send`'s message is a name and
//!   its wired inputs fit the taking flow's trigger fields. A message no flow takes is [`messages_ok`]'s, like a form's flow.
//! - **Components** (WC-27a, `docs/design.md` §23): a `Component` node's file, hash, declared fields and grants are judged by `component_ok`
//!   for each node, and at most `MAX_COMPONENTS` a site.
//! - **Unknown node kinds are refused on load** ([`unknown_kind`]), saying which version of the file would need them.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use chrono::{DateTime, NaiveDate};
use serde::{Deserialize, Serialize};

use crate::component::{MAX_COMPONENTS, component_ok};
use crate::data::RepeatFilter;
use crate::{Access, Element, Grants, InputKind, PROVIDER_KINDS, Provider, Site, Tag, action_ok, auth_ok, data_pages_ok};

/// The most collections a site has.
pub const MAX_COLLECTIONS: usize = 64;
/// The most fields a collection, a validation or a JSON response has.
pub const MAX_FIELDS: usize = 128;
/// The most flows a site has.
pub const MAX_FLOWS: usize = 256;
/// The most nodes a flow has.
pub const MAX_NODES: usize = 512;
/// The longest name or id, in characters.
pub const MAX_BACKEND_NAME: usize = 32;
/// The most options a choice has.
pub const MAX_OPTIONS: usize = 64;
/// The longest option, in characters.
pub const MAX_OPTION_CHARS: usize = 100;
/// The largest `max` of a [`FieldKind::Text`].
pub const MAX_TEXT: u32 = 1000;
/// The largest `max` of a [`FieldKind::LongText`].
pub const MAX_LONG_TEXT: u32 = 100_000;
/// The most rows a [`NodeKind::List`] reads.
pub const MAX_LIST_LIMIT: u32 = 1000;
/// The longest subject of a [`NodeKind::Notify`], in characters.
pub const MAX_SUBJECT_CHARS: usize = 200;
/// The longest literal text, in characters.
pub const MAX_LITERAL_CHARS: usize = 10_000;
/// The id every flow's request values are wired from.
pub const TRIGGER: &str = "trigger";
/// The longest an email address is (RFC 5321).
pub const EMAIL_BOUND: u32 = 254;
/// The longest an address is.
pub const URL_BOUND: u32 = 2048;
/// The most services a site has (WC-26a, `docs/design.md` §22).
pub const MAX_SERVICES: usize = 32;
/// The service a site is when it lists none: everything is in it.
pub const SITE_SERVICE: &str = "site";
/// The node kinds this release knows, as the file writes them.
pub const NODE_KINDS: [&str; 16] = [
    "validate",
    "store",
    "get",
    "list",
    "respond",
    "notify",
    "if",
    "forEach",
    "value",
    "send",
    "component",
    "seal",
    "update",
    "delete",
    "total",
    "text",
];
/// The trigger kinds this release knows, as the file writes them.
pub const TRIGGER_KINDS: [&str; 4] = ["form", "request", "schedule", "message"];
/// The field kinds this release knows, as the file writes them.
pub const FIELD_KINDS: [&str; 15] = [
    "text",
    "longText",
    "email",
    "url",
    "number",
    "bool",
    "date",
    "dateTime",
    "choice",
    "ref",
    "list",
    "person",
    "sealed",
    "picture",
    "sealedPicture",
];
/// The length of a person's opaque id: base64url of a SHA-256 (`docs/design.md` §20.1), without padding.
pub const PERSON_ID_CHARS: u32 = 43;
/// The longest a person's display name is, in characters, as a trigger field.
pub const PERSON_NAME_CHARS: u32 = 200;
/// The largest `side` of a [`FieldKind::Picture`]: the most a JPEG can have.
pub const MAX_PICTURE_SIDE: u32 = 65_535;

/// What a site's server holds and does. Left out of the file when empty, so a site without a backend is written as it was.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Backend {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub collections: Vec<Collection>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub flows: Vec<Flow>,
    /// The ways to sign in (WC-24a, `docs/design.md` §20.1). Never credentials.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub auth: Vec<Provider>,
    /// The roles the site declares, which an [`Access::Role`] may name.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub roles: Vec<String>,
    /// The roles that nobody has while they have certain others (WC-46, `docs/design.md` §45).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub roles_apart: Vec<RoleApart>,
    /// The named parts the backend is split into (WC-26a, `docs/design.md` §22). Empty is one service, [`SITE_SERVICE`], that holds
    /// everything; otherwise every collection and every flow is in exactly one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub services: Vec<Service>,
    /// The service that serves the pages, when more than one owns no collections.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub front: Option<String>,
}

/// A named part of the backend: the collections and flows it owns. Services talk by messages only ([`NodeKind::Send`]).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Service {
    pub id: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub collections: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub flows: Vec<String>,
}

impl Service {
    /// A service that owns nothing yet.
    pub fn new(id: impl Into<String>) -> Self {
        Self { id: id.into(), collections: Vec::new(), flows: Vec::new() }
    }
}

/// A role that nobody has while they have one of `not_with`: a market's mediator, say, who can't be one of the people who run it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RoleApart {
    pub role: String,
    pub not_with: Vec<String>,
}

impl Backend {
    /// The first of `roles` that is the reason `role` can't be had beside them, if one is.
    pub fn apart_from<'a>(&self, role: &str, roles: &'a [String]) -> Option<&'a str> {
        let rules = || self.roles_apart.iter().filter(|a| a.role == role);
        roles.iter().map(String::as_str).find(|r| rules().any(|a| a.not_with.iter().any(|n| n == r)))
    }

    /// Those of `given` that a person given all of them has: a role goes when another of them keeps it away. It is asked at every request,
    /// so it doesn't matter how or in which order someone came by their roles.
    pub fn roles_held(&self, given: &[String]) -> Vec<String> {
        given.iter().filter(|r| self.apart_from(r, given).is_none()).cloned().collect()
    }

    /// Whether there is nothing here.
    pub fn is_empty(&self) -> bool {
        self.collections.is_empty()
            && self.flows.is_empty()
            && self.auth.is_empty()
            && self.roles.is_empty()
            && self.roles_apart.is_empty()
            && self.services.is_empty()
            && self.front.is_none()
    }

    /// The service that serves the pages (and holds sign-in): the one `front` names, else the only one that owns no collections, else
    /// the first; [`SITE_SERVICE`] when the backend lists none.
    pub fn front_service(&self) -> String {
        if let Some(front) = &self.front {
            return front.clone();
        }
        let mut bare = self.services.iter().filter(|s| s.collections.is_empty());
        match (bare.next(), bare.next()) {
            (Some(only), None) => only.id.clone(),
            _ => self.services.first().map_or_else(|| SITE_SERVICE.to_owned(), |s| s.id.clone()),
        }
    }

    /// The service called `id`.
    pub fn service(&self, id: &str) -> Option<&Service> {
        self.services.iter().find(|s| s.id == id)
    }

    /// The service the flow `id` is in: [`SITE_SERVICE`] when the backend lists no services (and the flow exists), `None` for a
    /// flow that isn't there or that no service owns.
    pub fn service_of_flow(&self, id: &str) -> Option<&str> {
        self.flow(id)?;
        if self.services.is_empty() {
            return Some(SITE_SERVICE);
        }
        self.services.iter().find(|s| s.flows.iter().any(|f| f == id)).map(|s| s.id.as_str())
    }

    /// The service the collection `name` is in: [`SITE_SERVICE`] when the backend lists no services (and the collection exists),
    /// `None` for a collection that isn't there or that no service owns.
    pub fn service_of_collection(&self, name: &str) -> Option<&str> {
        self.collection(name)?;
        if self.services.is_empty() {
            return Some(SITE_SERVICE);
        }
        self.services.iter().find(|s| s.collections.iter().any(|c| c == name)).map(|s| s.id.as_str())
    }

    /// The flow whose trigger takes the message `name`.
    pub fn flow_taking(&self, name: &str) -> Option<&Flow> {
        self.flows.iter().find(|f| matches!(&f.trigger, Trigger::Message { name: n, .. } if n == name))
    }

    /// The collection called `name`.
    pub fn collection(&self, name: &str) -> Option<&Collection> {
        self.collections.iter().find(|c| c.name == name)
    }

    /// The flow with this id.
    pub fn flow(&self, id: &str) -> Option<&Flow> {
        self.flows.iter().find(|f| f.id == id)
    }
}

/// A table: rows of the same fields. Every row also has an `id`, which the server makes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Collection {
    pub name: String,
    #[serde(default)]
    pub fields: Vec<Field>,
    /// Who a page may show this collection's rows to (WC-28a, `docs/design.md` §24.1). `None`, the default, means no page may show
    /// it; left out of the file then. Only the designer sets it, never an agent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shown_to: Option<Access>,
}

impl Collection {
    /// The field called `name`.
    pub fn field(&self, name: &str) -> Option<&Field> {
        self.fields.iter().find(|f| f.name == name)
    }
}

/// One named, typed value of a collection, a validation or a request.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Field {
    pub name: String,
    pub kind: FieldKind,
    /// Whether a value must be given. For a text, also that it isn't empty.
    #[serde(default, skip_serializing_if = "is_false")]
    pub required: bool,
    /// Whether no two rows may hold the same value (WC-38d, `docs/design.md` §39.7), kept by the table. Rows with no value don't count as
    /// alike, and an email is the same whatever its capitals. Only a collection's field may have it.
    #[serde(default, skip_serializing_if = "is_false")]
    pub unique: bool,
    /// What a text must look like (WC-45, `docs/design.md` §44). Only a field of a [`NodeKind::Validate`] may have it: that is where a
    /// value is refused in words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub looks: Option<Looks>,
}

/// The most of [`Looks::starts`], and the most characters of one of them and of [`Looks::without`].
pub const MAX_STARTS: usize = 8;
pub const MAX_STARTS_CHARS: usize = 40;

/// What a text must look like, in four plain questions rather than a pattern: a pattern is easy to get wrong, and a refusal couldn't say in
/// words what was wrong with the text.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Looks {
    /// What it may begin with; with none, anything.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub starts: Vec<String>,
    /// The only characters it may be made of.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub letters: Option<Letters>,
    /// The fewest characters. The field's `max` is the most.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<u32>,
    /// What must not be anywhere in it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub without: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Letters {
    Digits,
    /// `0` to `9` and `a` to `f`, in either case.
    Hex,
    /// `0` to `9`, `A` to `Z` and `a` to `z`.
    Plain,
    /// [`Letters::Plain`] with `+`, `/` and `=`.
    Base64,
}

impl Looks {
    /// What is wrong with `text`, to follow the field's name: "must begin with 5". `None` when nothing is.
    pub fn fault(&self, text: &str) -> Option<String> {
        let made_of = |c: char| match self.letters {
            None => true,
            Some(Letters::Digits) => c.is_ascii_digit(),
            Some(Letters::Hex) => c.is_ascii_hexdigit(),
            Some(Letters::Plain) => c.is_ascii_alphanumeric(),
            Some(Letters::Base64) => c.is_ascii_alphanumeric() || matches!(c, '+' | '/' | '='),
        };
        if !self.starts.is_empty() && !self.starts.iter().any(|s| text.starts_with(s.as_str())) {
            return Some(format!("must begin with {}", self.starts.join(" or ")));
        }
        if !text.chars().all(made_of) {
            return Some(format!("must hold only {}", self.letters.map_or("", Letters::words)));
        }
        if let Some(min) = self.min
            && text.chars().count() < min as usize
        {
            return Some(format!("must be at least {min} characters long"));
        }
        self.without.as_ref().filter(|w| text.contains(w.as_str())).map(|w| format!("must not have {w} in it"))
    }

    fn ok(&self, kind: &FieldKind) -> Result<(), String> {
        let (FieldKind::Text { max } | FieldKind::LongText { max }) = kind else {
            return Err(format!("only a text can be told what to look like, not {}", kind_word(kind)));
        };
        let short = |s: &String| (1..=MAX_STARTS_CHARS).contains(&s.chars().count()) && !s.chars().any(char::is_control);
        if *self == Self::default() {
            return Err("what it must look like says nothing".to_owned());
        }
        if self.starts.len() > MAX_STARTS || !self.starts.iter().chain(&self.without).all(short) {
            return Err(format!(
                "what it begins with is at most {MAX_STARTS} texts, and each of them and what it is without is one line of 1 to {MAX_STARTS_CHARS} characters"
            ));
        }
        match self.min {
            Some(min) if min == 0 || min > *max => Err(format!("its fewest characters are 1 to {max}, its most, not {min}")),
            _ => Ok(()),
        }
    }
}

impl Letters {
    fn words(self) -> &'static str {
        match self {
            Self::Digits => "digits",
            Self::Hex => "digits and the letters a to f",
            Self::Plain => "digits and the letters a to z",
            Self::Base64 => "digits, the letters a to z, and + / =",
        }
    }
}

fn is_false(value: &bool) -> bool {
    !*value
}

impl Field {
    /// A field that isn't required.
    pub fn new(name: impl Into<String>, kind: FieldKind) -> Self {
        Self { name: name.into(), kind, required: false, unique: false, looks: None }
    }

    /// This field, required.
    pub fn required(mut self) -> Self {
        self.required = true;
        self
    }

    /// This field, looking like `looks`.
    pub fn looking(mut self, looks: Looks) -> Self {
        self.looks = Some(looks);
        self
    }

    /// This field, unique.
    pub fn unique(mut self) -> Self {
        self.unique = true;
        self
    }
}

/// What a field holds (`docs/design.md` §18.1). A fixed set: a new kind is added here, never typed in by a site.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum FieldKind {
    /// One line of at most `max` characters (1 to [`MAX_TEXT`]).
    Text {
        max: u32,
    },
    /// Several lines of at most `max` characters (1 to [`MAX_LONG_TEXT`]).
    LongText {
        max: u32,
    },
    Email,
    Url,
    Number {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        min: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max: Option<f64>,
        /// Whole numbers only.
        #[serde(default, skip_serializing_if = "is_false")]
        whole: bool,
    },
    Bool,
    /// A day, `YYYY-MM-DD`.
    Date,
    /// A moment, RFC 3339.
    DateTime,
    /// One of `options`.
    Choice {
        options: Vec<String>,
    },
    /// The id of a row of `collection`.
    Ref {
        collection: String,
    },
    /// Several of one kind, which is not itself a list.
    List {
        of: Box<FieldKind>,
    },
    /// A person, by their opaque id (`docs/design.md` §20.1): kept as text, and never an email or a name.
    Person,
    /// A text encrypted to the operator's OpenPGP keys by a [`NodeKind::Seal`], which is the only thing that makes one (WC-35a,
    /// `docs/design.md` §27). Nothing else fits a field of this kind, and no one can compare, filter or sort by it.
    Sealed,
    /// A picture a visitor sends with a form (WC-48, `docs/design.md` §47.2): a JPEG, PNG or WebP, which `serve` writes anew before it keeps it.
    /// Only a form makes one, and no one can compare, filter or sort by it.
    Picture {
        /// The most pixels its longer side is kept with (1 to [`MAX_PICTURE_SIDE`]); a larger one is made smaller. Without it, it keeps its size.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        side: Option<u32>,
    },
    /// A picture encrypted to the operator's OpenPGP keys by a [`NodeKind::Seal`], which is the only thing that makes one (WC-48c,
    /// `docs/design.md` §47.3): a file that nothing here can show, only hand over.
    SealedPicture,
}

impl FieldKind {
    /// Whether only a holder of the operator's keys can read a value of this kind.
    pub fn is_sealed(&self) -> bool {
        matches!(self, Self::Sealed | Self::SealedPicture)
    }

    /// What a value of this kind is, when nothing can be compared, found or ordered by it: the word goes on from "is".
    pub fn apart(&self) -> Option<&'static str> {
        match self {
            Self::Sealed | Self::SealedPicture => Some("sealed"),
            Self::Picture { .. } => Some("a picture"),
            _ => None,
        }
    }
}

/// A way in: when a flow runs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Trigger {
    /// A form of the site is sent. The forms that name the flow ([`Tag::Form`]'s `flow`) give its fields: their controls.
    Form,
    /// An HTTP request at `method` and `path` (a path on the site's server, as a form's action), with these fields: the
    /// query for a get, a JSON body for the rest.
    Request {
        method: Method,
        path: String,
        #[serde(default)]
        fields: Vec<Field>,
    },
    /// A schedule.
    Schedule { every: Every },
    /// A message from another flow, called `name`, with these fields.
    Message {
        name: String,
        #[serde(default)]
        fields: Vec<Field>,
    },
}

/// An HTTP method of a request trigger.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Method {
    Get,
    Post,
    Put,
    Delete,
}

impl Method {
    /// The word in OpenAPI and HTTP, lower case.
    pub fn word(self) -> &'static str {
        match self {
            Method::Get => "get",
            Method::Post => "post",
            Method::Put => "put",
            Method::Delete => "delete",
        }
    }
}

/// How often a scheduled flow runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Every {
    Hour,
    Day,
    Week,
}

/// A trigger and the nodes that follow it (`docs/design.md` §18.2).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Flow {
    pub id: String,
    pub trigger: Trigger,
    /// The first node to run, or none for a flow with nothing to do yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<String>,
    #[serde(default)]
    pub nodes: Vec<Node>,
    /// Who may ask for this flow (WC-24a); `anyone` unless set, and then left out of the file.
    #[serde(default, skip_serializing_if = "Access::is_anyone")]
    pub access: Access,
}

impl Flow {
    /// The node with this id.
    pub fn node(&self, id: &str) -> Option<&Node> {
        self.nodes.iter().find(|n| n.id == id)
    }
}

/// One step: what it does, the data wired into it, and which node runs after it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Node {
    pub id: String,
    pub kind: NodeKind,
    /// Data into its inputs, by the input's name ([`inputs_of`]).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub inputs: BTreeMap<String, Input>,
    /// The node that runs after this one, by port ([`NodeKind::ports`]).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub next: BTreeMap<Port, String>,
}

impl Node {
    /// What is wired into the node, by input name: its `inputs`, or for a page [`Response`] its `values` (WC-28a).
    pub fn wired(&self) -> &BTreeMap<String, Input> {
        match &self.kind {
            NodeKind::Respond { response: Response::Page { values, .. } } => values,
            _ => &self.inputs,
        }
    }

    /// [`Node::wired`], to change.
    pub fn wired_mut(&mut self) -> &mut BTreeMap<String, Input> {
        match &mut self.kind {
            NodeKind::Respond { response: Response::Page { values, .. } } => values,
            _ => &mut self.inputs,
        }
    }

    /// A node with nothing wired and nothing after it.
    pub fn new(id: impl Into<String>, kind: NodeKind) -> Self {
        Self { id: id.into(), kind, inputs: BTreeMap::new(), next: BTreeMap::new() }
    }

    /// This node with `input` wired from `source`.
    pub fn with_input(mut self, input: &str, source: Input) -> Self {
        self.inputs.insert(input.to_owned(), source);
        self
    }

    /// This node with `to` after it, at `port`.
    pub fn then(mut self, port: Port, to: &str) -> Self {
        self.next.insert(port, to.to_owned());
        self
    }
}

/// An exit of a node: where control goes next.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Port {
    /// After a node that doesn't branch.
    Next,
    /// An `If`, when it holds.
    Then,
    /// An `If`, when it doesn't.
    Else,
    /// A `ForEach`, for each item.
    Each,
    /// A `ForEach`, after the last.
    Done,
}

impl Port {
    /// The word the file and the commands use.
    pub fn word(self) -> &'static str {
        match self {
            Port::Next => "next",
            Port::Then => "then",
            Port::Else => "else",
            Port::Each => "each",
            Port::Done => "done",
        }
    }
}

/// The first node library (`docs/design.md` §18.3).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum NodeKind {
    /// Checks the values wired to it against `fields` (each input is a field of that name and kind) and passes them on.
    Validate { fields: Vec<Field> },
    /// Stores a row in `collection`: one input per field. Its output `id` is the new row's.
    Store { collection: String },
    /// Reads the row whose `id` is wired in. Its outputs are the row's fields.
    Get { collection: String },
    /// Reads up to `limit` rows of `collection`, those whose `filter` field equals the input `value` when a filter is set.
    /// Its output `items` is the list of their ids.
    List {
        collection: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        filter: Option<String>,
        limit: u32,
    },
    /// Answers the request: ends the flow.
    Respond { response: Response },
    /// Emails the site's owner (the address is `serve`'s configuration, never the site's file) the input `message`.
    Notify { subject: String },
    /// Compares the inputs `left` and `right`, and goes on at `then` or `else`.
    If { op: Compare },
    /// Runs the `each` chain once for each of the input `items`, with output `item`, then goes on at `done`.
    ForEach,
    /// A value: a literal, or a field of the request. Its output is `value`.
    Value { source: ValueSource },
    /// Publishes the message `message` (WC-26a, `docs/design.md` §22): the flow whose trigger is that message takes it. One input
    /// for each field of that trigger; no outputs; it goes on at `next`.
    Send { message: String },
    /// A WebAssembly component kept in the site's folder (WC-27a, `docs/design.md` §23): `file` is `components/<name>.wasm` and
    /// `sha256` pins its exact bytes. It has the declared `inputs`, wired like any node's, and gives the declared `outputs`. It
    /// reaches only what `grants` names, which only the designer sets. Nothing runs it yet: `serve` refuses a site that has one.
    Component {
        file: String,
        sha256: String,
        #[serde(default)]
        inputs: Vec<Field>,
        #[serde(default)]
        outputs: Vec<Field>,
        #[serde(default, skip_serializing_if = "Grants::is_empty")]
        grants: Grants,
    },
    /// Encrypts the values wired to it, one input for each of `fields`, together as one OpenPGP message (WC-35a, `docs/design.md` §27). Its
    /// output `sealed` is a [`FieldKind::Sealed`]. A field that is a picture is a message of its own, and the output of its name a
    /// [`FieldKind::SealedPicture`] (WC-48c); with nothing but pictures there is no `sealed`. `to` names the operator's list of public keys, the file `seal/<to>.pub.asc` in the folder
    /// `serve` keeps its data in: the site never says which keys those are. Where the values may go besides is [`crate::seal_faults`]'s.
    Seal { to: String, fields: Vec<Field> },
    /// Changes the row of `collection` whose `id` is wired in (WC-38c, `docs/design.md` §39.7): each field that is wired takes the value it
    /// is given, or none when there is none, and a field that isn't wired stays as it was. An empty text literal empties a field that may be
    /// empty, whatever its kind. A row that isn't there stops the flow. Its output `id` is the row's.
    Update { collection: String },
    /// Removes the row of `collection` whose `id` is wired in (WC-38c). A row that isn't there stops the flow, and so does one that other
    /// rows refer to, unless `with_referrers`: then those go too, and the rows that refer to them. No outputs.
    Delete {
        collection: String,
        #[serde(default, skip_serializing_if = "is_false")]
        with_referrers: bool,
    },
    /// How many rows of `collection` there are, or what their number field `sum` comes to (WC-38g): as [`crate::Tag::Total`], in a flow. Its
    /// output is `total`, a number.
    Total {
        collection: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        filter: Option<RepeatFilter>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sum: Option<String>,
    },
    /// Words with values in them (WC-38g): `{late} answers are late` has the input `late`, any one value, written as a person reads it. Its output
    /// is `text`. A brace round anything but a name is a brace.
    Text { text: String },
}

/// The inputs of a [`NodeKind::Text`]: each name between braces, once, in order.
pub fn text_names(text: &str) -> Vec<&str> {
    let mut names = Vec::new();
    for name in text_parts(text).into_iter().filter_map(Result::err) {
        if !names.contains(&name) {
            names.push(name);
        }
    }
    names
}

/// The words of a [`NodeKind::Text`] in order: `Ok` for what stands as it is, `Err` for the name of an input.
pub fn text_parts(text: &str) -> Vec<Result<&str, &str>> {
    let mut parts = Vec::new();
    let mut rest = text;
    while let Some((at, name)) = rest.char_indices().filter(|(_, c)| *c == '{').find_map(|(at, _)| {
        let (name, _) = rest.get(at + 1..)?.split_once('}')?;
        name_ok("name", name).is_ok().then_some((at, name))
    }) {
        parts.extend(rest.get(..at).filter(|t| !t.is_empty()).map(Ok));
        parts.push(Err(name));
        rest = rest.get(at + name.len() + 2..).unwrap_or_default();
    }
    parts.extend((!rest.is_empty()).then_some(Ok(rest)));
    parts
}

impl NodeKind {
    /// The word the file writes for this kind.
    pub fn word(&self) -> &'static str {
        match self {
            NodeKind::Validate { .. } => "validate",
            NodeKind::Store { .. } => "store",
            NodeKind::Get { .. } => "get",
            NodeKind::List { .. } => "list",
            NodeKind::Respond { .. } => "respond",
            NodeKind::Notify { .. } => "notify",
            NodeKind::If { .. } => "if",
            NodeKind::ForEach => "forEach",
            NodeKind::Value { .. } => "value",
            NodeKind::Send { .. } => "send",
            NodeKind::Component { .. } => "component",
            NodeKind::Seal { .. } => "seal",
            NodeKind::Update { .. } => "update",
            NodeKind::Delete { .. } => "delete",
            NodeKind::Total { .. } => "total",
            NodeKind::Text { .. } => "text",
        }
    }

    /// The collection whose rows this node reads or changes.
    pub fn collection(&self) -> Option<&str> {
        match self {
            NodeKind::Store { collection }
            | NodeKind::Get { collection }
            | NodeKind::List { collection, .. }
            | NodeKind::Update { collection }
            | NodeKind::Delete { collection, .. }
            | NodeKind::Total { collection, .. } => Some(collection),
            _ => None,
        }
    }

    /// [`NodeKind::collection`], to change.
    pub fn collection_mut(&mut self) -> Option<&mut String> {
        match self {
            NodeKind::Store { collection }
            | NodeKind::Get { collection }
            | NodeKind::List { collection, .. }
            | NodeKind::Update { collection }
            | NodeKind::Delete { collection, .. }
            | NodeKind::Total { collection, .. } => Some(collection),
            _ => None,
        }
    }

    /// The exits this kind has: none for a `Respond`, `then` and `else` for an `If`, `each` and `done` for a `ForEach`,
    /// `next` for the rest.
    pub fn ports(&self) -> &'static [Port] {
        match self {
            NodeKind::Respond { .. } => &[],
            NodeKind::If { .. } => &[Port::Then, Port::Else],
            NodeKind::ForEach => &[Port::Each, Port::Done],
            _ => &[Port::Next],
        }
    }
}

/// What a `Respond` sends.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Response {
    /// A page of the site, by its slug, with `values`: the page's inputs ([`crate::Page::inputs`]) by name, each wired like a node's
    /// input (WC-28a, `docs/design.md` §24.1). Left out of the file when empty. The node's own `inputs` stay empty: these are its inputs.
    /// An item page's one value is `id`, a row of its collection: the visitor is sent to that row's address (WC-38b).
    Page {
        page: String,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        values: BTreeMap<String, Input>,
    },
    /// A redirect to a path on the site's server.
    Redirect { to: String },
    /// A JSON object of these fields, one input each.
    Json { fields: Vec<Field> },
}

/// How an `If` compares.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Compare {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

/// Where a `Value` node's value comes from.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum ValueSource {
    /// A value written here, of this kind ([`literal_ok`]).
    Literal { kind: FieldKind, value: Literal },
    /// The request's field of this name.
    Request { field: String },
}

/// A value written into a site: text, a number or a yes or no.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Literal {
    Bool(bool),
    Number(f64),
    Text(String),
}

/// What is wired to an input: another node's output, or a literal.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Input {
    Wire { node: String, output: String },
    Literal(Literal),
}

impl Input {
    /// A wire from `node`'s `output`; `node` is [`TRIGGER`] for a request value.
    pub fn wire(node: &str, output: &str) -> Self {
        Input::Wire { node: node.to_owned(), output: output.to_owned() }
    }
}

/// A backend that breaks its rules.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BackendError {
    /// Where: a collection, a flow, a node, a form, in words.
    pub place: String,
    /// A sentence.
    pub why: String,
}

impl fmt::Display for BackendError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} ({})", self.why, self.place)
    }
}

impl std::error::Error for BackendError {}

fn fail<T>(place: impl Into<String>, why: impl Into<String>) -> Result<T, BackendError> {
    Err(BackendError { place: place.into(), why: why.into() })
}

/// Whether `text` can be a collection's, flow's, node's or field's name, or why not (a sentence): `[a-z][a-z0-9_]{0,31}`.
pub fn name_ok(what: &str, text: &str) -> Result<(), String> {
    let mut chars = text.chars();
    let first = chars.next().is_some_and(|c| c.is_ascii_lowercase());
    if !first || text.chars().count() > MAX_BACKEND_NAME || !text.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_') {
        return Err(format!("the {what} {text:?} must start with a-z and then use only a-z, 0-9 and _, at most {MAX_BACKEND_NAME} characters"));
    }
    Ok(())
}

/// The longest a value of this kind can be as text, for kinds that are text.
fn text_bound(kind: &FieldKind) -> Option<u32> {
    match kind {
        FieldKind::Text { max } | FieldKind::LongText { max } => Some(*max),
        FieldKind::Email => Some(EMAIL_BOUND),
        FieldKind::Url => Some(URL_BOUND),
        FieldKind::Person => Some(PERSON_ID_CHARS),
        FieldKind::Choice { options } => Some(options.iter().map(|o| u32::try_from(o.chars().count()).unwrap_or(u32::MAX)).max().unwrap_or(0)),
        _ => None,
    }
}

/// Whether a value of kind `from` can be wired to an input of kind `to` (`docs/design.md` §18.4: "every wire's kinds must
/// match"): the same kind with room for it (a text into a text that is at least as long, a number into a number whose range
/// holds its range, a choice into a choice of more options, a list into a list of something it fits); or an email, an
/// address or a choice into a text that is long enough.
pub fn assignable(from: &FieldKind, to: &FieldKind) -> bool {
    use FieldKind as K;
    match (from, to) {
        (K::Text { .. } | K::LongText { .. } | K::Email | K::Url | K::Choice { .. } | K::Person, K::Text { max } | K::LongText { max }) => {
            let long_into_line = matches!(from, K::LongText { .. }) && matches!(to, K::Text { .. });
            !long_into_line && text_bound(from).is_some_and(|b| b <= *max)
        }
        (K::Email, K::Email)
        | (K::Url, K::Url)
        | (K::Person, K::Person)
        | (K::Sealed, K::Sealed)
        | (K::Bool, K::Bool)
        | (K::Date, K::Date)
        | (K::DateTime, K::DateTime)
        | (K::Picture { .. }, K::Picture { .. })
        | (K::SealedPicture, K::SealedPicture) => true,
        (K::Number { min: a, max: b, whole: w }, K::Number { min: c, max: d, whole: v }) => (!*v || *w) && lower_ok(*a, *c) && upper_ok(*b, *d),
        (K::Choice { options: a }, K::Choice { options: b }) => a.iter().all(|o| b.contains(o)),
        (K::Ref { collection: a }, K::Ref { collection: b }) => a == b,
        (K::List { of: a }, K::List { of: b }) => assignable(a, b),
        _ => false,
    }
}

/// Whether a value of kind `from` can be checked into kind `to` by a `Validate`: any text, address, day or choice into any
/// other of those (a form sends text, and checking that it is an email is the point), a number into a number, a yes or no into
/// one, text or a row id into a reference, a list into a list of something checkable.
pub fn checkable(from: &FieldKind, to: &FieldKind) -> bool {
    use FieldKind as K;
    let texty =
        |k: &FieldKind| matches!(k, K::Text { .. } | K::LongText { .. } | K::Email | K::Url | K::Date | K::DateTime | K::Choice { .. } | K::Person);
    match (from, to) {
        (K::Number { .. }, K::Number { .. }) | (K::Bool, K::Bool) | (K::Picture { .. }, K::Picture { .. }) => true,
        (K::List { of: a }, K::List { of: b }) => checkable(a, b),
        (K::Ref { collection: a }, K::Ref { collection: b }) => a == b,
        (K::Ref { .. }, _) => false,
        (a, K::Ref { .. }) => texty(a),
        (a, b) => texty(a) && texty(b),
    }
}

fn lower_ok(from: Option<f64>, to: Option<f64>) -> bool {
    to.is_none_or(|t| from.is_some_and(|f| f >= t))
}

fn upper_ok(from: Option<f64>, to: Option<f64>) -> bool {
    to.is_none_or(|t| from.is_some_and(|f| f <= t))
}

/// Whether the literal `value` is a value of `kind`, or why not (a sentence).
pub fn literal_ok(kind: &FieldKind, value: &Literal) -> Result<(), String> {
    use FieldKind as K;
    let plain = |t: &str, lines: bool| !t.chars().any(|c| c.is_control() && !(lines && c == '\n'));
    match (kind, value) {
        (K::Text { max }, Literal::Text(t)) | (K::LongText { max }, Literal::Text(t)) => {
            let lines = matches!(kind, K::LongText { .. });
            if t.chars().count() > usize::try_from(*max).unwrap_or(usize::MAX) || !plain(t, lines) {
                return Err(format!("the text {t:?} isn't at most {max} characters {}", if lines { "of text" } else { "on one line" }));
            }
            Ok(())
        }
        (K::Email, Literal::Text(t)) => {
            let fine = t.len() <= EMAIL_BOUND as usize
                && !t.chars().any(|c| c.is_whitespace() || c.is_control())
                && t.split_once('@')
                    .is_some_and(|(l, d)| !l.is_empty() && d.contains('.') && !d.contains('@') && !d.starts_with('.') && !d.ends_with('.'));
            if fine { Ok(()) } else { Err(format!("{t:?} isn't an email address")) }
        }
        (K::Url, Literal::Text(t)) => {
            let fine = t.len() <= URL_BOUND as usize
                && !t.chars().any(|c| c.is_whitespace() || c.is_control())
                && (t.starts_with("https://") || t.starts_with("http://"))
                && t.len() > "https://".len();
            if fine { Ok(()) } else { Err(format!("{t:?} isn't an http or https address")) }
        }
        (K::Number { min, max, whole }, Literal::Number(n)) => {
            if !n.is_finite() || min.is_some_and(|m| *n < m) || max.is_some_and(|m| *n > m) || (*whole && n.fract() != 0.0) {
                return Err(format!("{n} isn't a number this field takes"));
            }
            Ok(())
        }
        (K::Bool, Literal::Bool(_)) => Ok(()),
        (K::Date, Literal::Text(t)) => {
            if NaiveDate::parse_from_str(t, "%Y-%m-%d").is_ok_and(|d| d.format("%Y-%m-%d").to_string() == *t) {
                Ok(())
            } else {
                Err(format!("{t:?} isn't a day written YYYY-MM-DD"))
            }
        }
        (K::DateTime, Literal::Text(t)) => {
            if DateTime::parse_from_rfc3339(t).is_ok() {
                Ok(())
            } else {
                Err(format!("{t:?} isn't a moment written as RFC 3339"))
            }
        }
        (K::Choice { options }, Literal::Text(t)) => {
            if options.contains(t) {
                Ok(())
            } else {
                Err(format!("{t:?} isn't one of the options"))
            }
        }
        (K::Ref { .. } | K::List { .. }, _) => Err("a row or a list can't be written as a literal".to_owned()),
        (K::Sealed | K::SealedPicture, _) => Err("a sealed value can't be written as a literal: only a seal node makes one".to_owned()),
        (K::Picture { .. }, _) => Err("a picture can't be written as a literal: a form sends one".to_owned()),
        (K::Person, _) => Err("a person can't be written as a literal: their id comes from signing in".to_owned()),
        _ => Err(format!("the value isn't the kind of value {} takes", kind_word(kind))),
    }
}

/// The word for a kind in a sentence.
pub fn kind_word(kind: &FieldKind) -> &'static str {
    match kind {
        FieldKind::Text { .. } => "a text",
        FieldKind::LongText { .. } => "a long text",
        FieldKind::Email => "an email",
        FieldKind::Url => "an address",
        FieldKind::Number { .. } => "a number",
        FieldKind::Bool => "a yes or no",
        FieldKind::Date => "a date",
        FieldKind::DateTime => "a date and time",
        FieldKind::Choice { .. } => "a choice",
        FieldKind::Ref { .. } => "a reference",
        FieldKind::List { .. } => "a list",
        FieldKind::Person => "a person",
        FieldKind::Sealed => "a sealed value",
        FieldKind::Picture { .. } => "a picture",
        FieldKind::SealedPicture => "a sealed picture",
    }
}

/// A kind in full, limits included, for a sentence that says why two kinds don't fit: "text of up to 200 characters", "a number
/// from 1 to 5, whole numbers only", "a list of a reference to notes". [`kind_word`] is the same without the limits.
pub fn kind_phrase(kind: &FieldKind) -> String {
    match kind {
        FieldKind::Text { max } => format!("text of up to {max} characters"),
        FieldKind::LongText { max } => format!("long text of up to {max} characters"),
        FieldKind::Number { min, max, whole } => {
            let mut s = String::from("a number");
            match (min, max) {
                (Some(a), Some(b)) => s.push_str(&format!(" from {a} to {b}")),
                (Some(a), None) => s.push_str(&format!(" of at least {a}")),
                (None, Some(b)) => s.push_str(&format!(" of at most {b}")),
                (None, None) => {}
            }
            if *whole {
                s.push_str(if min.is_some() || max.is_some() { ", whole numbers only" } else { " (whole numbers only)" });
            }
            s
        }
        FieldKind::Choice { options } => format!("a choice of {}", options.iter().map(|o| format!("{o:?}")).collect::<Vec<_>>().join(", ")),
        FieldKind::Ref { collection } => format!("a reference to {collection}"),
        FieldKind::List { of } => format!("a list of {}", kind_phrase(of)),
        other => kind_word(other).to_owned(),
    }
}

/// What an `If` can compare: values of one class.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Class {
    Str,
    Num,
    Bool,
    Date,
    DateTime,
    Ref(String),
    List,
    /// A sealed value or a picture.
    Apart,
}

fn class_of(kind: &FieldKind) -> Class {
    match kind {
        FieldKind::Text { .. } | FieldKind::LongText { .. } | FieldKind::Email | FieldKind::Url | FieldKind::Choice { .. } | FieldKind::Person => {
            Class::Str
        }
        FieldKind::Number { .. } => Class::Num,
        FieldKind::Bool => Class::Bool,
        FieldKind::Date => Class::Date,
        FieldKind::DateTime => Class::DateTime,
        FieldKind::Ref { collection } => Class::Ref(collection.clone()),
        FieldKind::List { .. } => Class::List,
        FieldKind::Sealed | FieldKind::Picture { .. } | FieldKind::SealedPicture => Class::Apart,
    }
}

fn literal_class(value: &Literal) -> Class {
    match value {
        Literal::Bool(_) => Class::Bool,
        Literal::Number(_) => Class::Num,
        Literal::Text(_) => Class::Str,
    }
}

/// What an input wants of what is wired to it.
#[derive(Clone, Debug, PartialEq)]
pub enum Want {
    /// A value that fits this kind.
    Kind(FieldKind),
    /// A value that can be checked into this kind: what a `Validate` takes, since checking is its job ([`checkable`]).
    Check(FieldKind),
    /// Any list.
    AnyList,
    /// Any one value; `If` then wants the other side to be of its class.
    Any,
}

/// One input of a node.
#[derive(Clone, Debug, PartialEq)]
pub struct Socket {
    pub name: String,
    pub want: Want,
    /// Whether the flow can't run without it. Not refused when missing: the check reports it.
    pub required: bool,
}

/// The inputs a node has, from its kind: each `Validate`, `Store` and JSON `Respond` field, each input of a page `Respond`'s page, the `id` of
/// `Get`, `Update` and `Delete`, each field an `Update` may change, `List`'s `value` when it filters, `Notify`'s `message`, `If`'s `left` and `right`, `ForEach`'s `items`, and each field of the trigger of the
/// flow that takes a `Send`'s message.
pub fn inputs_of(kind: &NodeKind, site: &Site) -> Result<Vec<Socket>, String> {
    let backend = &site.backend;
    let of_fields =
        |fields: &[Field]| fields.iter().map(|f| Socket { name: f.name.clone(), want: Want::Kind(f.kind.clone()), required: f.required }).collect();
    let collection = |name: &str| backend.collection(name).ok_or_else(|| format!("there is no collection {name:?}"));
    let row_of = |c: &str| Socket { name: "id".to_owned(), want: Want::Kind(FieldKind::Ref { collection: c.to_owned() }), required: true };
    Ok(match kind {
        NodeKind::Validate { fields } => {
            fields.iter().map(|f| Socket { name: f.name.clone(), want: Want::Check(f.kind.clone()), required: f.required }).collect()
        }
        NodeKind::Store { collection: c } => of_fields(&collection(c)?.fields),
        NodeKind::Get { collection: c } | NodeKind::Delete { collection: c, .. } => {
            collection(c)?;
            vec![row_of(c)]
        }
        // Which fields change is said by which are wired, so none has to be.
        NodeKind::Update { collection: c } => {
            let fields = collection(c)?.fields.iter();
            let change = |f: &Field| Socket { name: f.name.clone(), want: Want::Kind(f.kind.clone()), required: false };
            std::iter::once(row_of(c)).chain(fields.map(change)).collect()
        }
        NodeKind::List { collection: c, filter, .. } => match filter {
            Some(name) => {
                let field = collection(c)?.field(name).ok_or_else(|| format!("collection {c:?} has no field {name:?} to filter by"))?;
                if let Some(what) = field.kind.apart() {
                    return Err(format!("the field {name:?} of {c:?} is {what}, so nothing can be found by it"));
                }
                vec![Socket { name: "value".to_owned(), want: Want::Kind(field.kind.clone()), required: true }]
            }
            None => {
                collection(c)?;
                Vec::new()
            }
        },
        NodeKind::Respond { response: Response::Json { fields } } => of_fields(fields),
        // The page's declared inputs (WC-28a). A page the site doesn't have is `node_config_ok`'s to refuse.
        NodeKind::Respond { response: Response::Page { page, .. } } => {
            let target = site.pages.iter().find(|p| p.slug == *page);
            match target.and_then(|p| p.item.as_ref()) {
                // An item page is answered at the address of one row (WC-38b).
                Some(c) => vec![row_of(c)],
                None => target.map_or_else(Vec::new, |p| of_fields(&p.inputs)),
            }
        }
        NodeKind::Respond { .. } | NodeKind::Value { .. } => Vec::new(),
        NodeKind::Total { collection: c, filter, .. } => crate::data::filter_inputs(collection(c)?, filter.as_ref())
            .into_iter()
            .map(|(name, field)| Socket { name: name.to_owned(), want: Want::Kind(field.kind.clone()), required: true })
            .collect(),
        NodeKind::Text { text } => text_names(text).into_iter().map(|n| Socket { name: n.to_owned(), want: Want::Any, required: true }).collect(),
        NodeKind::Notify { .. } => {
            vec![Socket { name: "message".to_owned(), want: Want::Kind(FieldKind::LongText { max: MAX_LITERAL_CHARS as u32 }), required: true }]
        }
        NodeKind::If { .. } => vec![
            Socket { name: "left".to_owned(), want: Want::Any, required: true },
            Socket { name: "right".to_owned(), want: Want::Any, required: true },
        ],
        NodeKind::ForEach => vec![Socket { name: "items".to_owned(), want: Want::AnyList, required: true }],
        // What the taking flow's trigger carries. A message no flow takes has no inputs: it is a Problem, not a refusal.
        NodeKind::Send { message } => match backend.flow_taking(message).map(|f| &f.trigger) {
            Some(Trigger::Message { fields, .. }) => of_fields(fields),
            _ => Vec::new(),
        },
        NodeKind::Component { inputs, .. } => of_fields(inputs),
        NodeKind::Seal { fields, .. } => of_fields(fields),
    })
}

/// The values a flow's trigger gives its nodes: what the request carries ([`request_fields`]) and, when the flow's `access`
/// isn't `anyone`, who is asking: `person.id` (a person), `person.name` (text, not required) and `person.roles` (a list of
/// text), which `serve` fills from the session and never from the request (`docs/design.md` §20.1). Last, for every flow, when it runs by the
/// server's clock: `time.now` (a date and time) and `time.today` (a date, in the site's time zone).
pub fn trigger_fields(site: &Site, flow: &Flow) -> Result<Vec<Field>, String> {
    let mut fields = request_fields(site, flow)?;
    if !flow.access.is_anyone() {
        fields.push(Field::new("person.id", FieldKind::Person).required());
        fields.push(Field::new("person.name", FieldKind::Text { max: PERSON_NAME_CHARS }));
        fields.push(Field::new("person.roles", FieldKind::List { of: Box::new(FieldKind::Text { max: MAX_BACKEND_NAME as u32 }) }).required());
    }
    fields.push(Field::new("time.now", FieldKind::DateTime).required());
    fields.push(Field::new("time.today", FieldKind::Date).required());
    Ok(fields)
}

/// The values a flow's request carries, as fields: a request's or a message's own, and for a form trigger the fields the
/// controls of the forms that name the flow make ([`form_fields`]). Empty for a schedule. Not who is asking: that is
/// [`trigger_fields`]'s, and no request carries it.
pub fn request_fields(site: &Site, flow: &Flow) -> Result<Vec<Field>, String> {
    match &flow.trigger {
        Trigger::Request { fields, .. } | Trigger::Message { fields, .. } => Ok(fields.clone()),
        Trigger::Schedule { .. } => Ok(Vec::new()),
        Trigger::Form => {
            let mut all: Vec<Field> = Vec::new();
            for form in forms_naming(site, &flow.id) {
                for field in form_fields(form)? {
                    match all.iter().find(|f| f.name == field.name) {
                        Some(seen) if *seen != field => {
                            return Err(format!("the forms that name the flow {:?} don't agree on what {:?} is", flow.id, field.name));
                        }
                        Some(_) => {}
                        None => all.push(field),
                    }
                }
            }
            Ok(all)
        }
    }
}

/// Every form of the site that names the flow `id`, in page order.
pub fn forms_naming<'a>(site: &'a Site, id: &str) -> Vec<&'a Element> {
    let mut found = Vec::new();
    for page in &site.pages {
        let mut todo: Vec<&Element> = page.body.iter().rev().collect();
        while let Some(el) = todo.pop() {
            if matches!(&el.tag, Tag::Form { flow: Some(f), .. } if f == id) {
                found.push(el);
            }
            todo.extend(el.children.iter().rev());
        }
    }
    found
}

/// What one name is, as the controls of a form send it.
struct Sent<'a> {
    name: &'a str,
    controls: Vec<&'a Tag>,
    options: Vec<String>,
}

/// The fields a form sends: one per control name, in the order they first appear. A text is a text, an email an email, a
/// number a number (its smallest and largest read), a day a date, a lone checkbox a yes or no, radios (and a select) a
/// choice of their values, checkboxes sharing a name a list of a choice, a text area a long text, a hidden field a text, a picture a picture; a
/// field is required when a control of its name is.
pub fn form_fields(form: &Element) -> Result<Vec<Field>, String> {
    let mut sent: Vec<Sent<'_>> = Vec::new();
    let mut todo: Vec<&Element> = form.children.iter().rev().collect();
    while let Some(el) = todo.pop() {
        let (name, options): (&str, Vec<String>) = match &el.tag {
            Tag::Input { name, value, kind, .. } => {
                let value = match kind {
                    InputKind::Checkbox => value.clone().unwrap_or_else(|| "on".to_owned()),
                    _ => value.clone().unwrap_or_default(),
                };
                (name, vec![value])
            }
            Tag::Textarea { name, .. } => (name, Vec::new()),
            Tag::Select { name, .. } => {
                // The empty option is no choice made, which is a value left out.
                let options = el
                    .children
                    .iter()
                    .filter_map(|c| match &c.tag {
                        Tag::SelectOption { value } if !value.is_empty() => Some(value.clone()),
                        _ => None,
                    })
                    .collect();
                (name, options)
            }
            _ => {
                todo.extend(el.children.iter().rev());
                continue;
            }
        };
        match sent.iter_mut().find(|s| s.name == name) {
            Some(s) => {
                s.controls.push(&el.tag);
                for o in options {
                    if !s.options.contains(&o) {
                        s.options.push(o);
                    }
                }
            }
            None => sent.push(Sent { name, controls: vec![&el.tag], options }),
        }
    }
    let mut fields = Vec::with_capacity(sent.len());
    for s in sent {
        name_ok("name of a control of a form that names a flow", s.name)?;
        let required = s
            .controls
            .iter()
            .any(|t| matches!(t, Tag::Input { required: true, .. } | Tag::Textarea { required: true, .. } | Tag::Select { required: true, .. }));
        let first = s.controls.first().copied();
        let choice = |options: Vec<String>| {
            if options.is_empty() || options.len() > MAX_OPTIONS || options.iter().any(|o| o.is_empty() || o.chars().count() > MAX_OPTION_CHARS) {
                FieldKind::Text { max: MAX_TEXT }
            } else {
                FieldKind::Choice { options }
            }
        };
        let kind = match first {
            Some(Tag::Select { rows: Some(rows), .. }) => FieldKind::Ref { collection: rows.collection.clone() },
            Some(Tag::Input { kind: InputKind::Radio, .. }) | Some(Tag::Select { .. }) => choice(s.options),
            Some(Tag::Input { kind: InputKind::Checkbox, .. }) if s.controls.len() > 1 => FieldKind::List { of: Box::new(choice(s.options)) },
            Some(Tag::Input { kind: InputKind::Checkbox, .. }) => FieldKind::Bool,
            Some(Tag::Input { kind: InputKind::Email, .. }) => FieldKind::Email,
            Some(Tag::Input { kind: InputKind::Url, .. }) => FieldKind::Url,
            Some(Tag::Input { kind: InputKind::Date, .. }) => FieldKind::Date,
            Some(Tag::Input { kind: InputKind::Picture, .. }) => FieldKind::Picture { side: None },
            Some(Tag::Input { kind: InputKind::Number, min, max, .. }) => {
                let read = |b: &Option<String>| b.as_deref().and_then(|t| t.parse::<f64>().ok()).filter(|n| n.is_finite());
                FieldKind::Number { min: read(min), max: read(max), whole: false }
            }
            Some(Tag::Input { kind: InputKind::Tel, .. }) => FieldKind::Text { max: 40 },
            Some(Tag::Textarea { .. }) => FieldKind::LongText { max: 10_000 },
            _ => FieldKind::Text { max: MAX_TEXT },
        };
        fields.push(Field { required, ..Field::new(s.name, kind) });
    }
    Ok(fields)
}

/// What a [`NodeKind::Seal`] of `fields` gives, by name: `sealed`, of every field that is words, and each picture as itself.
pub fn seal_outputs(fields: &[Field]) -> impl Iterator<Item = (&str, FieldKind)> {
    let picture = |f: &&Field| matches!(f.kind, FieldKind::Picture { .. });
    let words = fields.iter().any(|f| !picture(&f)).then_some(("sealed", FieldKind::Sealed));
    words.into_iter().chain(fields.iter().filter(picture).map(|f| (f.name.as_str(), FieldKind::SealedPicture)))
}

/// The kind of the output `output` of node `node` of `flow` (`node` is [`TRIGGER`] for a request value), or `None` when
/// there is no such output. A `ForEach`'s `item` is what its wired list is a list of: only when the list comes from a node
/// that isn't itself a `ForEach` (a list is never of lists, so a `ForEach` is never the source of another).
pub fn output_kind(site: &Site, flow: &Flow, node: &str, output: &str) -> Option<FieldKind> {
    let backend = &site.backend;
    if node == TRIGGER {
        return trigger_fields(site, flow).ok()?.into_iter().find(|f| f.name == output).map(|f| f.kind);
    }
    let n = flow.node(node)?;
    let from_fields = |fields: &[Field]| fields.iter().find(|f| f.name == output).map(|f| f.kind.clone());
    match &n.kind {
        NodeKind::Validate { fields } => from_fields(fields),
        NodeKind::Store { collection } | NodeKind::Update { collection } => {
            (output == "id").then(|| FieldKind::Ref { collection: collection.clone() })
        }
        NodeKind::Get { collection } => {
            if output == "id" {
                Some(FieldKind::Ref { collection: collection.clone() })
            } else {
                from_fields(&backend.collection(collection)?.fields)
            }
        }
        NodeKind::List { collection, .. } => {
            (output == "items").then(|| FieldKind::List { of: Box::new(FieldKind::Ref { collection: collection.clone() }) })
        }
        NodeKind::Value { source } => {
            if output != "value" {
                return None;
            }
            match source {
                ValueSource::Literal { kind, .. } => Some(kind.clone()),
                ValueSource::Request { field } => trigger_fields(site, flow).ok()?.into_iter().find(|f| f.name == *field).map(|f| f.kind),
            }
        }
        NodeKind::ForEach => {
            if output != "item" {
                return None;
            }
            match n.inputs.get("items") {
                Some(Input::Wire { node: from, output: out }) => {
                    let source = flow.node(from);
                    if source.is_some_and(|s| matches!(s.kind, NodeKind::ForEach)) {
                        return None;
                    }
                    match output_kind(site, flow, from, out)? {
                        FieldKind::List { of } => Some(*of),
                        _ => None,
                    }
                }
                _ => None,
            }
        }
        NodeKind::Component { outputs, .. } => from_fields(outputs),
        NodeKind::Seal { fields, .. } => seal_outputs(fields).find(|(name, _)| *name == output).map(|(_, kind)| kind),
        // How many rows there are is a whole number, so it goes where only one does. A sum is any number.
        NodeKind::Total { sum, .. } => (output == "total").then_some(match sum {
            Some(_) => FieldKind::Number { min: None, max: None, whole: false },
            None => FieldKind::Number { min: Some(0.0), max: None, whole: true },
        }),
        NodeKind::Text { .. } => (output == "text").then_some(FieldKind::LongText { max: MAX_LITERAL_CHARS as u32 }),
        NodeKind::Respond { .. } | NodeKind::Notify { .. } | NodeKind::If { .. } | NodeKind::Send { .. } | NodeKind::Delete { .. } => None,
    }
}

fn kind_ok(kind: &FieldKind, backend: &Backend, in_list: bool) -> Result<(), String> {
    match kind {
        FieldKind::Text { max } if !(1..=MAX_TEXT).contains(max) => Err(format!("a text is 1 to {MAX_TEXT} characters long, not {max}")),
        FieldKind::LongText { max } if !(1..=MAX_LONG_TEXT).contains(max) => {
            Err(format!("a long text is 1 to {MAX_LONG_TEXT} characters long, not {max}"))
        }
        FieldKind::Number { min, max, .. } => {
            if min.is_some_and(|n| !n.is_finite()) || max.is_some_and(|n| !n.is_finite()) {
                return Err("a number's smallest and largest are numbers".to_owned());
            }
            match (min, max) {
                (Some(lo), Some(hi)) if lo > hi => Err("a number's smallest is over its largest".to_owned()),
                _ => Ok(()),
            }
        }
        FieldKind::Choice { options } => {
            if options.is_empty() || options.len() > MAX_OPTIONS {
                return Err(format!("a choice has 1 to {MAX_OPTIONS} options"));
            }
            let mut seen = BTreeSet::new();
            for o in options {
                if o.is_empty() || o.chars().count() > MAX_OPTION_CHARS || o.chars().any(char::is_control) {
                    return Err(format!("an option is one line of 1 to {MAX_OPTION_CHARS} characters, not {o:?}"));
                }
                if !seen.insert(o) {
                    return Err(format!("the option {o:?} is there twice"));
                }
            }
            Ok(())
        }
        FieldKind::Ref { collection } => {
            if backend.collection(collection).is_some() {
                Ok(())
            } else {
                Err(format!("there is no collection {collection:?} to refer to"))
            }
        }
        FieldKind::List { of } => {
            if in_list || matches!(**of, FieldKind::List { .. }) {
                return Err("a list is of one thing, not of lists".to_owned());
            }
            if of.apart().is_some() {
                return Err(format!("{} isn't kept in a list", kind_word(of)));
            }
            kind_ok(of, backend, true)
        }
        FieldKind::Picture { side: Some(side) } if !(1..=MAX_PICTURE_SIDE).contains(side) => {
            Err(format!("a picture's longer side is kept with 1 to {MAX_PICTURE_SIDE} pixels, not {side}"))
        }
        _ => Ok(()),
    }
}

/// No field of the list is sealed ([`FieldKind::is_sealed`]); `what` begins the sentence when one is.
pub(crate) fn none_sealed(fields: &[Field], what: &str) -> Result<(), String> {
    match fields.iter().find(|f| f.kind.is_sealed()) {
        Some(f) => Err(format!("{what} a sealed value ({:?}): only a seal node makes one", f.name)),
        None => Ok(()),
    }
}

/// No field of the list is a picture, sealed or not; `what` begins the sentence when one is.
pub(crate) fn no_pictures(fields: &[Field], what: &str) -> Result<(), String> {
    match fields.iter().find(|f| matches!(f.kind, FieldKind::Picture { .. } | FieldKind::SealedPicture)) {
        Some(f) => Err(format!("{what} a picture ({:?}): it goes from a form into a row", f.name)),
        None => Ok(()),
    }
}

/// The rules on a list of fields, none of which says what it must look like.
///
/// `unique` is judged by the caller that has a table ([`backend_ok`]): anywhere else there are no rows to compare, and it says nothing.
pub(crate) fn fields_ok(fields: &[Field], backend: &Backend) -> Result<(), String> {
    match fields.iter().find(|f| f.looks.is_some()) {
        Some(f) => Err(format!("field {:?}: only a validate node's field says what it must look like", f.name)),
        None => checked_fields_ok(fields, backend),
    }
}

fn checked_fields_ok(fields: &[Field], backend: &Backend) -> Result<(), String> {
    if fields.len() > MAX_FIELDS {
        return Err(format!("there are at most {MAX_FIELDS} fields, not {}", fields.len()));
    }
    let mut seen = BTreeSet::new();
    for f in fields {
        name_ok("field name", &f.name)?;
        if f.name == "id" {
            return Err("a field can't be called id: it is the row's own".to_owned());
        }
        if !seen.insert(f.name.as_str()) {
            return Err(format!("the field {:?} is there twice", f.name));
        }
        kind_ok(&f.kind, backend, false)
            .and_then(|()| f.looks.as_ref().map_or(Ok(()), |l| l.ok(&f.kind)))
            .map_err(|why| format!("field {:?}: {why}", f.name))?;
    }
    Ok(())
}

/// Whether a collection's field of this kind may be [`Field::unique`]: one short value that is stored as it is.
pub fn may_be_unique(kind: &FieldKind) -> bool {
    !matches!(kind, FieldKind::LongText { .. } | FieldKind::Bool | FieldKind::List { .. }) && kind.apart().is_none()
}

/// Judges the backend of a site (see the module's list); the first break is returned. Run by file open, every edit command
/// and export, after the forms are judged ([`crate::forms_ok`]). Walks with its own stacks, so a deep graph can't overflow.
pub fn backend_ok(site: &Site) -> Result<(), BackendError> {
    let backend = &site.backend;
    if backend.collections.len() > MAX_COLLECTIONS {
        return fail("collections", format!("a site has at most {MAX_COLLECTIONS} collections, not {}", backend.collections.len()));
    }
    auth_ok(site)?;
    if backend.flows.len() > MAX_FLOWS {
        return fail("flows", format!("a site has at most {MAX_FLOWS} flows, not {}", backend.flows.len()));
    }
    let mut names = BTreeSet::new();
    for c in &backend.collections {
        let place = format!("collection {}", c.name);
        name_ok("collection name", &c.name).or_else(|why| fail(place.clone(), why))?;
        if !names.insert(c.name.as_str()) {
            return fail(place, format!("two collections are called {:?}", c.name));
        }
        fields_ok(&c.fields, backend).or_else(|why| fail(place.clone(), why))?;
        if let Some(f) = c.fields.iter().find(|f| f.unique && !may_be_unique(&f.kind)) {
            return fail(place, format!("the field {:?} is {}, and that can't be unique", f.name, kind_word(&f.kind)));
        }
    }
    services_ok(backend)?;
    let mut ids = BTreeSet::new();
    let mut routes: BTreeMap<(Method, String), &str> = BTreeMap::new();
    let mut messages = BTreeSet::new();
    for flow in &backend.flows {
        let place = format!("flow {}", flow.id);
        name_ok("flow id", &flow.id).or_else(|why| fail(place.clone(), why))?;
        if !ids.insert(flow.id.as_str()) {
            return fail(place, format!("two flows are called {:?}", flow.id));
        }
        match &flow.trigger {
            Trigger::Form | Trigger::Schedule { .. } => {}
            Trigger::Request { method, path, fields } => {
                if path.is_empty() {
                    return fail(place, "a request trigger needs a path, like /api/contact");
                }
                action_ok(path).or_else(|why| fail(place.clone(), why))?;
                if routes.insert((*method, path.clone()), &flow.id).is_some() {
                    return fail(place, format!("another flow is already triggered by {} {path}", method.word()));
                }
                fields_ok(fields, backend).or_else(|why| fail(place.clone(), why))?;
                // Nothing could say that what a request carries was sealed, or to whom.
                none_sealed(fields, "a request can't carry").or_else(|why| fail(place.clone(), why))?;
                no_pictures(fields, "a request can't carry").or_else(|why| fail(place.clone(), why))?;
            }
            Trigger::Message { name, fields } => {
                name_ok("message name", name).or_else(|why| fail(place.clone(), why))?;
                if !messages.insert(name.as_str()) {
                    return fail(place, format!("two flows take the message {name:?}"));
                }
                fields_ok(fields, backend).or_else(|why| fail(place.clone(), why))?;
                no_pictures(fields, "a message can't carry").or_else(|why| fail(place.clone(), why))?;
            }
        }
        flow_ok(site, flow).or_else(|why| fail(place, why))?;
    }
    let components: usize = backend.flows.iter().map(|f| f.nodes.iter().filter(|n| matches!(n.kind, NodeKind::Component { .. })).count()).sum();
    if components > MAX_COMPONENTS {
        return fail("flows", format!("a site has at most {MAX_COMPONENTS} component nodes, not {components}"));
    }
    forms_ok_for_flows(site, &mut routes)?;
    data_pages_ok(site)?;
    crate::served_ok(site)
}

/// The services (WC-26a): their ids, that every collection and flow is in exactly one and none that isn't there is named, and
/// that `front` names one. The data rule (a flow reads only its own service's collections) is [`flow_ok`]'s.
fn services_ok(backend: &Backend) -> Result<(), BackendError> {
    if backend.services.is_empty() {
        return match &backend.front {
            Some(front) => fail("front", format!("the front service is {front:?}, and the site has no services")),
            None => Ok(()),
        };
    }
    if backend.services.len() > MAX_SERVICES {
        return fail("services", format!("a site has at most {MAX_SERVICES} services, not {}", backend.services.len()));
    }
    let mut ids = BTreeSet::new();
    for s in &backend.services {
        let place = format!("service {}", s.id);
        name_ok("service id", &s.id).or_else(|why| fail(place.clone(), why))?;
        if !ids.insert(s.id.as_str()) {
            return fail(place, format!("two services are called {:?}", s.id));
        }
        for c in &s.collections {
            if backend.collection(c).is_none() {
                return fail(place, format!("it owns the collection {c:?}, which doesn't exist"));
            }
        }
        for f in &s.flows {
            if backend.flow(f).is_none() {
                return fail(place, format!("it owns the flow {f:?}, which doesn't exist"));
            }
        }
    }
    for c in &backend.collections {
        let owners: Vec<&str> = backend.services.iter().filter(|s| s.collections.contains(&c.name)).map(|s| s.id.as_str()).collect();
        match owners.as_slice() {
            [_] => {}
            [] => return fail(format!("collection {}", c.name), "no service owns it; every collection is in exactly one service".to_owned()),
            _ => {
                return fail(format!("collection {}", c.name), format!("{} own it; every collection is in exactly one service", list_words(&owners)));
            }
        }
    }
    for f in &backend.flows {
        let owners: Vec<&str> = backend.services.iter().filter(|s| s.flows.contains(&f.id)).map(|s| s.id.as_str()).collect();
        match owners.as_slice() {
            [_] => {}
            [] => return fail(format!("flow {}", f.id), "no service owns it; every flow is in exactly one service".to_owned()),
            _ => return fail(format!("flow {}", f.id), format!("{} own it; every flow is in exactly one service", list_words(&owners))),
        }
    }
    if let Some(front) = &backend.front
        && !ids.contains(front.as_str())
    {
        return fail("front", format!("the front service is {front:?}, which isn't one of the site's services"));
    }
    Ok(())
}

fn list_words(ids: &[&str]) -> String {
    ids.iter().map(|i| format!("{i:?}")).collect::<Vec<_>>().join(" and ")
}

/// A `Send` whose message no flow takes: where it is and what it sends.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UntakenMessage {
    pub flow: String,
    pub node: String,
    pub message: String,
}

/// Every `Send` whose message no flow's trigger takes, flow by flow, node by node. Not a refusal of [`backend_ok`]: a message can be
/// sent before the flow that takes it is made, so it is a problem while editing and [`messages_ok`]'s at export.
pub fn untaken_messages(site: &Site) -> Vec<UntakenMessage> {
    let backend = &site.backend;
    let mut found = Vec::new();
    for flow in &backend.flows {
        for node in &flow.nodes {
            if let NodeKind::Send { message } = &node.kind
                && backend.flow_taking(message).is_none()
            {
                found.push(UntakenMessage { flow: flow.id.clone(), node: node.id.clone(), message: message.clone() });
            }
        }
    }
    found
}

/// Every message sent is taken by a flow; the first that isn't is returned. Not part of [`backend_ok`], for the reason
/// [`form_flows_ok`] isn't: export and serve run this, and the editor reports it as a problem.
pub fn messages_ok(site: &Site) -> Result<(), BackendError> {
    match untaken_messages(site).into_iter().next() {
        Some(u) => fail(
            format!("flow {}, node {}", u.flow, u.node),
            format!("the node sends the message {:?}, which no flow takes; a flow triggered by that message has to exist", u.message),
        ),
        None => Ok(()),
    }
}

/// Every form that names a flow that is there and triggered by a form has its controls named as fields are; two flows never
/// post to one path.
fn forms_ok_for_flows<'a>(site: &'a Site, routes: &mut BTreeMap<(Method, String), &'a str>) -> Result<(), BackendError> {
    for page in &site.pages {
        let mut todo: Vec<&Element> = page.body.iter().rev().collect();
        while let Some(el) = todo.pop() {
            if let Tag::Form { action, flow: Some(id) } = &el.tag {
                let place = format!("form {:?} on page {:?}", el.name, page.slug);
                // A form naming no flow, or one a form doesn't trigger, is judged by [`form_flows_ok`] at export and serve, and is a
                // Problem while editing, so the designer can mend it in any order (issue #61).
                let Some(flow) = site.backend.flow(id).filter(|f| f.trigger == Trigger::Form) else {
                    todo.extend(el.children.iter().rev());
                    continue;
                };
                form_fields(el).or_else(|why| fail(place.clone(), why))?;
                if !action.is_empty() {
                    match routes.get(&(Method::Post, action.clone())) {
                        Some(other) if *other != id.as_str() => {
                            return fail(place, format!("the action {action} already belongs to the flow {other:?}"));
                        }
                        _ => {
                            routes.insert((Method::Post, action.clone()), flow.id.as_str());
                        }
                    }
                }
            }
            todo.extend(el.children.iter().rev());
        }
    }
    Ok(())
}

/// What is wrong with the flow a form names, when it names one: `None` when the flow is there and triggered by a form.
pub fn form_flow_fault(site: &Site, flow: &str) -> Option<FormFlowFault> {
    match site.backend.flow(flow) {
        None => Some(FormFlowFault::Missing),
        Some(f) if f.trigger != Trigger::Form => Some(FormFlowFault::NotForm),
        Some(_) => None,
    }
}

/// Why a form can't post to the flow it names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormFlowFault {
    /// No flow has that id.
    Missing,
    /// The flow is triggered by something other than a form.
    NotForm,
}

/// Every form that names a flow names one that is there and triggered by a form; the first that doesn't is returned. Not part
/// of [`backend_ok`], which file open and every edit command run, so a designer can name a flow before making it or change a
/// trigger before the form: export and serve run this, and the editor reports it as a problem.
pub fn form_flows_ok(site: &Site) -> Result<(), BackendError> {
    for page in &site.pages {
        let mut todo: Vec<&Element> = page.body.iter().rev().collect();
        while let Some(el) = todo.pop() {
            if let Tag::Form { flow: Some(id), .. } = &el.tag {
                let place = format!("form {:?} on page {:?}", el.name, page.slug);
                match form_flow_fault(site, id) {
                    Some(FormFlowFault::Missing) => return fail(place, format!("the form names the flow {id:?}, which doesn't exist")),
                    Some(FormFlowFault::NotForm) => {
                        return fail(place, format!("the form names the flow {id:?}, which isn't triggered by a form"));
                    }
                    None => {}
                }
            }
            todo.extend(el.children.iter().rev());
        }
    }
    Ok(())
}

/// The edges of control from a node: `(port, to)`.
fn exits(node: &Node) -> impl Iterator<Item = (Port, &str)> {
    node.next.iter().map(|(p, to)| (*p, to.as_str()))
}

/// Whether the control edges of `flow`, less every `each` edge, have a cycle.
fn next_cycles(flow: &Flow) -> bool {
    let index: BTreeMap<&str, usize> = flow.nodes.iter().enumerate().map(|(i, n)| (n.id.as_str(), i)).collect();
    let edges: Vec<Vec<usize>> =
        flow.nodes.iter().map(|n| exits(n).filter(|(p, _)| *p != Port::Each).filter_map(|(_, to)| index.get(to).copied()).collect()).collect();
    has_cycle(&edges)
}

/// Whether a graph (a list of each node's successors) has a cycle, found with a stack of our own.
fn has_cycle(edges: &[Vec<usize>]) -> bool {
    // 0 not seen, 1 on the path, 2 done.
    let mut state = vec![0_u8; edges.len()];
    for root in 0..edges.len() {
        if state.get(root).copied() != Some(0) {
            continue;
        }
        let mut stack: Vec<(usize, usize)> = vec![(root, 0)];
        if let Some(s) = state.get_mut(root) {
            *s = 1;
        }
        while let Some((node, i)) = stack.pop() {
            let next = edges.get(node).and_then(|e| e.get(i)).copied();
            match next {
                Some(to) => {
                    stack.push((node, i.saturating_add(1)));
                    match state.get(to).copied() {
                        Some(1) => return true,
                        Some(0) => {
                            if let Some(s) = state.get_mut(to) {
                                *s = 1;
                            }
                            stack.push((to, 0));
                        }
                        _ => {}
                    }
                }
                None => {
                    if let Some(s) = state.get_mut(node) {
                        *s = 2;
                    }
                }
            }
        }
    }
    false
}

fn flow_ok(site: &Site, flow: &Flow) -> Result<(), String> {
    if flow.nodes.len() > MAX_NODES {
        return Err(format!("a flow has at most {MAX_NODES} nodes, not {}", flow.nodes.len()));
    }
    let mut ids = BTreeSet::new();
    for n in &flow.nodes {
        name_ok("node id", &n.id)?;
        if n.id == TRIGGER {
            return Err(format!("a node can't be called {TRIGGER}: that is where the request's values are wired from"));
        }
        if !ids.insert(n.id.as_str()) {
            return Err(format!("two nodes are called {:?}", n.id));
        }
    }
    if let Some(start) = &flow.start
        && !ids.contains(start.as_str())
    {
        return Err(format!("the flow starts at {start:?}, which isn't one of its nodes"));
    }
    let trigger = trigger_fields(site, flow)?;
    for n in &flow.nodes {
        let at = |why: String| format!("node {}: {why}", n.id);
        node_config_ok(site, &n.kind, &trigger).map_err(at)?;
        component_ok(&site.backend, &flow.id, site.profile, &n.kind).map_err(at)?;
        service_data_ok(&site.backend, flow, &n.kind).map_err(at)?;
        if matches!(n.kind, NodeKind::Update { .. } | NodeKind::Delete { .. }) && matches!(flow.trigger, Trigger::Request { method: Method::Get, .. })
        {
            return Err(at(
                "a get only reads, since a link on any site can ask for one; change or remove a row with another method, or from a form".to_owned()
            ));
        }
        for (port, to) in exits(n) {
            if !n.kind.ports().contains(&port) {
                return Err(at(format!("a {} node has no {} exit", n.kind.word(), port.word())));
            }
            if !ids.contains(to) {
                return Err(at(format!("its {} exit goes to {to:?}, which isn't one of the flow's nodes", port.word())));
            }
        }
        wires_ok(site, flow, n).map_err(at)?;
    }
    if next_cycles(flow) {
        return Err("the nodes run in a circle; only a forEach may loop, through its each exit".to_owned());
    }
    if data_cycles(flow) {
        return Err("a node's value depends on itself through the wires".to_owned());
    }
    Ok(())
}

/// A node uses only a collection of its own flow's service (WC-26a). Ownership itself is [`services_ok`]'s, so a
/// flow or collection no service owns is not judged here.
fn service_data_ok(backend: &Backend, flow: &Flow, kind: &NodeKind) -> Result<(), String> {
    if backend.services.is_empty() {
        return Ok(());
    }
    let Some(collection) = kind.collection() else { return Ok(()) };
    match (backend.service_of_flow(&flow.id), backend.service_of_collection(collection)) {
        (Some(mine), Some(theirs)) if mine != theirs => Err(format!(
            "the flow {:?} is in the service {mine:?}, and the collection {collection:?} is in the service {theirs:?}; a service keeps its own data, so ask {theirs:?} by message (a send node) instead",
            flow.id
        )),
        _ => Ok(()),
    }
}

fn node_config_ok(site: &Site, kind: &NodeKind, trigger: &[Field]) -> Result<(), String> {
    let backend = &site.backend;
    let has = |c: &str| backend.collection(c).map(|_| ()).ok_or_else(|| format!("there is no collection {c:?}"));
    match kind {
        NodeKind::Validate { fields } => {
            checked_fields_ok(fields, backend)?;
            none_sealed(fields, "a validate can't check")
        }
        NodeKind::Store { collection } | NodeKind::Get { collection } | NodeKind::Update { collection } | NodeKind::Delete { collection, .. } => {
            has(collection)
        }
        NodeKind::List { collection, filter, limit } => {
            has(collection)?;
            if !(1..=MAX_LIST_LIMIT).contains(limit) {
                return Err(format!("a list reads 1 to {MAX_LIST_LIMIT} rows, not {limit}"));
            }
            if filter.is_some() { inputs_of(kind, site).map(|_| ()) } else { Ok(()) }
        }
        NodeKind::Respond { response } => match response {
            Response::Page { page, .. } => {
                if site.pages.iter().any(|p| p.slug == *page) {
                    Ok(())
                } else {
                    Err(format!("the response is the page {page:?}, which the site doesn't have"))
                }
            }
            Response::Redirect { to } => {
                if to.is_empty() {
                    return Err("a redirect needs a path to go to".to_owned());
                }
                action_ok(to)
            }
            Response::Json { fields } => {
                fields_ok(fields, backend)?;
                no_pictures(fields, "an answer can't carry")
            }
        },
        NodeKind::Notify { subject } => {
            if subject.trim().is_empty() || subject.chars().count() > MAX_SUBJECT_CHARS || subject.chars().any(char::is_control) {
                return Err(format!("a subject is one line of 1 to {MAX_SUBJECT_CHARS} characters"));
            }
            Ok(())
        }
        NodeKind::If { .. } | NodeKind::ForEach => Ok(()),
        NodeKind::Total { collection, filter, sum } => {
            let c = backend.collection(collection).ok_or_else(|| format!("there is no collection {collection:?}"))?;
            crate::data::flow_total_ok(c, filter.as_ref(), sum.as_deref())
        }
        NodeKind::Text { text } => {
            if text.trim().is_empty() || text.chars().count() > MAX_LITERAL_CHARS || text.chars().any(|c| c.is_control() && c != '\n') {
                return Err(format!("a text is 1 to {MAX_LITERAL_CHARS} characters, with a name between braces where a value goes"));
            }
            Ok(())
        }
        NodeKind::Send { message } => name_ok("message name", message),
        NodeKind::Seal { to, fields } => {
            name_ok("list of keys", to)?;
            if fields.is_empty() {
                return Err("a seal node needs a field to seal".to_owned());
            }
            fields_ok(fields, backend)?;
            none_sealed(fields, "a seal node doesn't seal again")?;
            // The output of its name would be the one that all the words go into.
            match fields.iter().find(|f| f.name == "sealed" && matches!(f.kind, FieldKind::Picture { .. })) {
                Some(_) => Err("a picture that is sealed can't be called \"sealed\": that is what the words come out as".to_owned()),
                None => Ok(()),
            }
        }
        // A component is judged by `component_ok`, which needs the flow it is in.
        NodeKind::Component { .. } => Ok(()),
        NodeKind::Value { source } => match source {
            ValueSource::Literal { kind, value } => {
                kind_ok(kind, backend, false)?;
                literal_ok(kind, value)
            }
            ValueSource::Request { field } => {
                if trigger.iter().any(|f| f.name == *field) {
                    Ok(())
                } else {
                    Err(format!("the request has no field {field:?}"))
                }
            }
        },
    }
}

/// What is wired into a node: its `inputs`, or for a page `Respond` its `values` (and then `inputs` must be empty).
fn wires_of(node: &Node) -> Result<&BTreeMap<String, Input>, String> {
    if matches!(&node.kind, NodeKind::Respond { response: Response::Page { .. } }) && !node.inputs.is_empty() {
        return Err("a respond with a page takes what it shows in its values, not in inputs".to_owned());
    }
    Ok(node.wired())
}

/// What an input holds, as a kind to compare: a wire's output kind, or a literal's class.
enum Held {
    Kind(FieldKind),
    Literal(Literal),
}

/// Whether `kind` changes the field `name` of a row, and that field may have no value.
fn may_be_emptied(site: &Site, kind: &NodeKind, name: &str) -> bool {
    let NodeKind::Update { collection } = kind else { return false };
    site.backend.collection(collection).and_then(|c| c.field(name)).is_some_and(|f| !f.required)
}

fn wires_ok(site: &Site, flow: &Flow, node: &Node) -> Result<(), String> {
    let sockets = inputs_of(&node.kind, site)?;
    let wired = wires_of(node)?;
    let mut held: BTreeMap<&str, Held> = BTreeMap::new();
    for (name, input) in wired {
        let Some(socket) = sockets.iter().find(|s| s.name == *name) else {
            return Err(format!("a {} node has no input {name:?}", node.kind.word()));
        };
        let kind = match input {
            Input::Wire { node: from, output } => {
                if from.as_str() != TRIGGER && flow.node(from).is_none() {
                    return Err(format!("the input {name:?} is wired from {from:?}, which isn't one of the flow's nodes"));
                }
                let Some(kind) = output_kind(site, flow, from, output) else {
                    return Err(format!("the input {name:?} is wired from {from:?}'s output {output:?}, which it doesn't have"));
                };
                held.insert(name, Held::Kind(kind.clone()));
                Some(kind)
            }
            Input::Literal(value) => {
                held.insert(name, Held::Literal(value.clone()));
                None
            }
        };
        match (&socket.want, input, kind) {
            // The owner is mailed the sealed message itself, whatever its length.
            (_, _, Some(FieldKind::Sealed)) if matches!(node.kind, NodeKind::Notify { .. }) => {}
            (Want::Any, _, Some(kind)) if kind.apart().is_some() => {
                return Err(format!("the input {name:?} is {}, which can't be compared", kind_word(&kind)));
            }
            (Want::Kind(want), Input::Wire { node: from, output }, Some(got)) => {
                if !assignable(&got, want) {
                    return Err(format!("the input {name:?} takes {}, and {from}.{output} is {}", kind_phrase(want), kind_phrase(&got)));
                }
            }
            (Want::Check(want), Input::Wire { node: from, output }, Some(got)) => {
                if !checkable(&got, want) {
                    return Err(format!("the input {name:?} checks {}, and {from}.{output} is {}", kind_phrase(want), kind_phrase(&got)));
                }
            }
            (_, Input::Literal(Literal::Text(t)), _) if t.is_empty() && may_be_emptied(site, &node.kind, name) => {}
            (Want::Kind(want) | Want::Check(want), Input::Literal(value), _) => {
                literal_ok(want, value).map_err(|why| format!("the input {name:?}: {why}"))?;
            }
            (Want::AnyList, Input::Wire { node: from, output }, Some(got)) => {
                if !matches!(got, FieldKind::List { .. }) {
                    return Err(format!("the input {name:?} takes a list, and {from}.{output} is {}", kind_phrase(&got)));
                }
            }
            (Want::AnyList, Input::Literal(_), _) => return Err(format!("the input {name:?} takes a list, which can't be written as a literal")),
            _ => {}
        }
    }
    if let NodeKind::If { op } = &node.kind
        && let (Some(left), Some(right)) = (held.get("left"), held.get("right"))
    {
        let class = |h: &Held| match h {
            Held::Kind(k) => class_of(k),
            Held::Literal(l) => literal_class(l),
        };
        let (a, b) = (class(left), class(right));
        if a != b {
            return Err("an if compares two values of one kind: the two sides aren't".to_owned());
        }
        let ordered = matches!(a, Class::Num | Class::Date | Class::DateTime);
        if a == Class::List || (!ordered && !matches!(op, Compare::Eq | Compare::Ne)) {
            return Err("only numbers, days and moments are compared by size; other values are equal or not".to_owned());
        }
    }
    Ok(())
}

/// Whether the data wires between nodes have a cycle.
fn data_cycles(flow: &Flow) -> bool {
    let index: BTreeMap<&str, usize> = flow.nodes.iter().enumerate().map(|(i, n)| (n.id.as_str(), i)).collect();
    let edges: Vec<Vec<usize>> = flow
        .nodes
        .iter()
        .map(|n| {
            n.wired()
                .values()
                .filter_map(|i| match i {
                    Input::Wire { node, .. } => index.get(node.as_str()).copied(),
                    Input::Literal(_) => None,
                })
                .collect()
        })
        .collect();
    has_cycle(&edges)
}

/// A file that names something this release doesn't know, as a sentence: the first node, trigger or field kind in the
/// backend of the site at `site` (a parsed file's `site`) that isn't in [`NODE_KINDS`], [`TRIGGER_KINDS`] or
/// [`FIELD_KINDS`], with the version the file says it is, so a newer file says which release it needs. `None` when every
/// kind is known.
pub fn unknown_kind(site: &serde_json::Value, version: u64) -> Option<String> {
    let backend = site.get("backend")?;
    let said = |what: &str, word: &str| {
        format!(
            "the {what} {word:?} isn't one this release knows: the file says it is version {version}, and a WebCraft that reads that version, or a newer one, is needed"
        )
    };
    let mut todo: Vec<&serde_json::Value> = vec![backend];
    while let Some(v) = todo.pop() {
        match v {
            serde_json::Value::Object(map) => {
                for (key, child) in map {
                    // A provider has an id, a kind and a label; a node has an id and a kind; a field has a name and a kind.
                    let provider = key == "kind" && map.contains_key("label");
                    let known = match key.as_str() {
                        "kind" if provider => {
                            child.get("type").and_then(serde_json::Value::as_str).map(|w| (w, "provider kind", PROVIDER_KINDS.as_slice()))
                        }
                        "kind" => child.get("type").and_then(serde_json::Value::as_str).map(|w| (w, "node kind", NODE_KINDS.as_slice())),
                        "trigger" => child.get("type").and_then(serde_json::Value::as_str).map(|w| (w, "trigger kind", TRIGGER_KINDS.as_slice())),
                        _ => None,
                    };
                    if let Some((word, what, list)) = known {
                        // A `kind` is a field kind when it sits in a field or a literal value; the node kinds are in a node.
                        let in_node = map.contains_key("id") && map.contains_key("kind") && !map.contains_key("name");
                        let list = if provider {
                            list
                        } else if key == "kind" && !in_node {
                            FIELD_KINDS.as_slice()
                        } else {
                            list
                        };
                        let what = if provider {
                            what
                        } else if key == "kind" && !in_node {
                            "field kind"
                        } else {
                            what
                        };
                        if !list.contains(&word) {
                            return Some(said(what, word));
                        }
                        // Each kind takes only its own settings: an openId provider an issuer, a local one who may sign up.
                        let allowed: &[&str] = match word {
                            "openId" => &["type", "issuer"],
                            "local" => &["type", "signUp"],
                            _ => &["type"],
                        };
                        if provider && child.as_object().is_some_and(|o| o.keys().any(|k| !allowed.contains(&k.as_str()))) {
                            return Some(format!(
                                "the provider kind {word:?} takes a setting it doesn't have: an openId provider has an issuer, a local one has signUp, and the others have none"
                            ));
                        }
                    }
                    todo.push(child);
                }
            }
            serde_json::Value::Array(items) => todo.extend(items.iter()),
            _ => {}
        }
    }
    None
}
