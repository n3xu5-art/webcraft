//! A web site as WebCraft edits it.
//!
//! A [`Site`] holds [`Page`]s; each page's body is a tree of [`Element`]s. Every element is a real
//! HTML element chosen by the designer (a [`Tag`]), not a box that an exporter guesses a tag for.
//! Layout is described the way CSS lays things out ([`Layout`]: normal flow, a stack that becomes
//! flexbox, or a grid), never as fixed positions, so the output reflows. Breakpoints override
//! layout and size from a minimum width up (mobile first).
//!
//! The model is plain data. Building it from a design document (FigCraft's, for instance) belongs
//! in an adapter, kept apart so the source of the design can change without touching export.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

mod auth;
mod backend;
mod canary;
mod carousel;
mod code;
mod colour;
mod component;
mod content;
mod data;
mod drawing;
pub mod file;
mod font;
mod form;
mod handover;
mod host;
pub mod limits;
mod media;
mod media_files;
mod mirror;
mod part;
pub mod profile;
mod review;
mod seal;
mod served;
mod video;

pub use auth::{
    Access, GOOGLE_ISSUER, LOCAL_ISSUER, MAX_ISSUER_CHARS, MAX_LABEL_CHARS, MAX_PROVIDERS, MAX_ROLES, N3XU5_ISSUER, PROVIDER_KINDS, Provider,
    ProviderKind, RESERVED, RESERVED_FILES, SIGN_OUT_NO_PROVIDER, SignUp, auth_ok, client_id_variable, issuer_ok, secret_variable, sign_out_ok,
};

pub use backend::{
    Backend, BackendError, Collection, Compare, EMAIL_BOUND, Every, FIELD_KINDS, Field, FieldKind, Flow, FormFlowFault, Input, Letters, Literal,
    Looks, MAX_BACKEND_NAME, MAX_COLLECTIONS, MAX_FIELDS, MAX_FLOWS, MAX_LIST_LIMIT, MAX_LITERAL_CHARS, MAX_LONG_TEXT, MAX_NODES, MAX_OPTION_CHARS,
    MAX_OPTIONS, MAX_PICTURE_SIDE, MAX_SERVICES, MAX_STARTS, MAX_STARTS_CHARS, MAX_SUBJECT_CHARS, MAX_TEXT, Method, NODE_KINDS, Node, NodeKind,
    PERSON_ID_CHARS, PERSON_NAME_CHARS, Port, Response, RoleApart, SITE_SERVICE, Service, Socket, TRIGGER, TRIGGER_KINDS, Trigger, URL_BOUND,
    UntakenMessage, ValueSource, Want, assignable, backend_ok, checkable, form_fields, form_flow_fault, form_flows_ok, forms_naming, inputs_of,
    kind_phrase, kind_word, literal_ok, may_be_unique, messages_ok, name_ok, output_kind, request_fields, seal_outputs, text_names, text_parts,
    trigger_fields, unknown_kind, untaken_messages,
};

pub use component::{
    COMPONENT_DIR, COMPONENT_EXT, Grants, MAX_COMPONENT_BYTES, MAX_COMPONENT_FIELDS, MAX_COMPONENTS, MAX_HTTP_GRANTS, component_name, component_path,
    is_public, origin_ok, sha256_ok,
};

pub use colour::{Colour, Mode, NotAColour, Paint, PaintPlace, Theme, Token, TokenError, contrast, paints, tokens_ok};

pub use code::{
    CodeError, IslandScripts, IslandSyntax, MAX_ISLAND_BYTES, MAX_ISLAND_SCRIPT_HASHES, MAX_PAGE_CODE_BYTES, MAX_STYLE_ISLAND_BYTES, PageCode,
    code_ok, island_source_error, page_code_error, page_code_ok, style_island_error, style_island_ok, unknown_syntax,
};

pub use font::{
    Case, Font, FontFile, Generic, LETTER_SPACINGS, LINE_HEIGHTS, MAX_FAMILIES, MAX_FAMILY_CHARS, MAX_FONT_FILES, MAX_REMEMBER_CHARS,
    MAX_SWITCH_LABEL_CHARS, TextAlign, TypeError, family_ok, font_format, font_ok, font_src_ok, has_mode_switch, letter_spacing_ok, line_height_ok,
    remember_ok, switch_labels_ok, type_ok, weight_ok,
};

pub use form::{
    FormError, InputFields, InputKind, MAX_ACTION_BYTES, MAX_IDENT_CHARS, MAX_PLACEHOLDER_CHARS, MAX_VALUE_CHARS, action_ok, forms_ok, ident_ok,
    input_error, label_error, option_error, page_forms_ok, select_error, textarea_error,
};

pub use canary::{CanaryError, DEFAULT_CANARY_DAYS, MAX_CANARY_DAYS, MIN_CANARY_DAYS, canary_days_ok, site_canary_ok};

pub use handover::{HandoverError, MAX_DESIGNER_CHARS, MAX_HANDOVER_NOTE_CHARS, designer_ok, handover_note_ok, site_handover_ok};

pub use host::{
    HostError, HostRef, MAX_ACCOUNT_CHARS, MAX_HOST_ID_CHARS, MAX_HOST_PATH_CHARS, MAX_HOST_URL_CHARS, MAX_N3XU5_SITE, MAX_NAME_CHARS,
    MAX_REMOTE_PATH_CHARS, MAX_WORKER_CHARS, PUBLIC_ADDRESS_SENTENCE, host_ref_ok, public_address_ok, site_host_ok,
};

pub use mirror::{MAIN, MAX_MIRROR_ID_CHARS, MAX_MIRROR_NAME_CHARS, MAX_MIRRORS, Mirror, MirrorError, mirrors_ok};
pub use part::{Parts, each_outside, keep_parts, parts, parts_ok, places};
pub use profile::{Finding, ONION_CSP, ONION_LIMIT, OutsideLink, Profile, Rule, RuleId};

pub use review::{MAX_MARK_ID_CHARS, MAX_MARK_TEXT_CHARS, ReviewError, ReviewMark, Role, mark_id_ok, mark_text_error, review_ok};
pub use seal::{SEALED_HEAD, SEALED_MAX_CHARS, SEALED_TAIL, SealFault, SealWhy, seal_faults, sealed_ok, sealing_ok, tip_id_ok, unsealing};
pub use served::{Idle, ServedPart, sealed_to, served_fault, served_ok, served_parts};

pub use content::{ContentError, Place, content_ok, may_follow, may_have_text, may_hold, page_content_ok, tag_phrase, why_not_here};

pub use carousel::{MAX_CAROUSEL_LABEL_CHARS, MIN_SLIDES, carousel_error, carousel_ok, has_carousel};

pub use media::{
    MAX_MEDIA_PATH_BYTES, MAX_MEDIA_SOURCES, MAX_MEDIA_TITLE_CHARS, MAX_MEDIA_TRACKS, MAX_TRACK_LABEL_CHARS, MediaError, MediaFormat, MediaKind,
    MediaTrack, TrackKind, has_media, media_error, media_ok, transcript_ok,
};
pub use media_files::{MAX_TRACK_FILE_BYTES, SNIFF_BYTES, is_vtt, sniff_media, srt_to_vtt};

pub use video::{
    MAX_POSTER_BYTES, MAX_VIDEO_TITLE_CHARS, VideoError, VideoHost, VideoLoad, YOUTUBE_ID_LEN, embed_url, page_third_party_count, poster_ok,
    third_party_count, video_error, video_id_in, video_id_ok, video_ok, video_title_ok, watch_url,
};

pub use data::{
    ASKING, FilterBy, Finds, GroupBy, HOLE_SRC_PREFIX, MAX_PAGE_INPUTS, MAX_TIME_ZONE_CHARS, PageFeed, RepeatFilter, RepeatGroup, RepeatOrder,
    at_least_as_strict, collections_shown, data_pages_ok, followed, hole_in, hole_of_src, is_search_form, page_has_data, page_title, search_inputs,
    searched, site_has_data, site_needs_version_3, site_needs_version_4, time_zone_ok,
};

pub use drawing::{DrawingError, MAX_DRAWN, drawing_ok, element_drawing_ok, rect_ok};

/// A whole site: its pages, the language its text is in, and its breakpoints.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Site {
    pub name: String,
    /// BCP 47 language tag for `<html lang>` (for example `en`).
    pub lang: String,
    pub pages: Vec<Page>,
    /// Breakpoints, by id. An element's [`Element::at`] refers to these ids.
    pub breakpoints: Vec<Breakpoint>,
    /// Colours chosen once and used by id ([`Paint::Token`]), in the order the editor lists them.
    #[serde(default)]
    pub tokens: Vec<Token>,
    /// Fonts chosen once and used by id ([`Style::font`], [`Theme::font`]), in the order the editor
    /// lists them (`docs/design.md` §13).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fonts: Vec<Font>,
    /// The page's own background and text colour.
    #[serde(default)]
    pub theme: Theme,
    /// Whether the site has been handed over: while it is on, [`Element::role`] and [`Token::role`]
    /// decide who may change what (`docs/design.md` §14.6); with it off they change nothing.
    #[serde(default, skip_serializing_if = "is_false")]
    pub handover: bool,
    /// Who the client should ask, as the designer wants it said ("Nova, nova@example.org"), at most
    /// [`MAX_DESIGNER_CHARS`] characters of one line (`docs/design.md` §14.6). Agents may read it and never write it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub designer: Option<String>,
    /// The designer's own words to the client, at most [`MAX_HANDOVER_NOTE_CHARS`] characters. Agents may read it and
    /// never write it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub handover_note: Option<String>,
    /// Where the site is published: which provider and its settings that are not secret (`docs/design.md` §14.5).
    /// Never a credential: those live in the keychain.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host: Option<HostRef>,
    /// What the site's server holds and does: collections of fields and flows of nodes (`docs/design.md` §18). Left out of
    /// the file when empty, so a site without one is written as it always was.
    #[serde(default, skip_serializing_if = "Backend::is_empty")]
    pub backend: Backend,
    /// The profile the site holds itself to (WC-25a, `docs/design.md` §21): `none` unless set, and then left out of the file. Under
    /// `onion`, what breaks a rule of the profile is a problem while editing, and export and `serve` refuse the site.
    #[serde(default, skip_serializing_if = "Profile::is_none")]
    pub profile: Profile,
    /// After how many days the operator's signed canary is called stale in `serve`'s status (WC-25c, `docs/design.md` §21.1): 1 to
    /// 365, 14 unless set, and then left out of the file.
    #[serde(default = "canary::default_days", skip_serializing_if = "canary::is_default_days")]
    pub canary_days: u16,
    /// Stylesheet rules the model can't hold (a `:hover`, a `max-width` query, `@keyframes`), kept as
    /// text and written at the end of `style.css`. Left out when empty. A file that holds one is version
    /// 2, so an older build refuses it instead of dropping the rules. WebCraft never parses or runs it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style_island: Option<String>,
    /// The other versions this design is published as (WC-34, `docs/design.md` §26): none unless set, and then left out of the file.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mirrors: Vec<Mirror>,
    /// Whether the inline scripts of the site's HTML islands may run under `webcraft-cli serve` (issue #85, `docs/design.md` §29):
    /// `blocked` unless set, and then left out of the file.
    #[serde(default, skip_serializing_if = "IslandScripts::is_blocked")]
    pub island_scripts: IslandScripts,
    /// The time zone the site's dates and times are shown in, an IANA name such as `America/New_York` (#206e, `docs/design.md` §36.4):
    /// `UTC` unless set, and then left out of the file. The model judges its shape ([`time_zone_ok`]); `serve` refuses at start a
    /// name its time-zone database doesn't have.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time_zone: Option<String>,
    /// Whether export writes `sitemap.xml` when the site has a public address (#203e, `docs/design.md` §37.4): on unless set, and
    /// then left out of the file.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub sitemap: bool,
    /// The public address of the version [`Site::version`] made, when it is a mirror's: that mirror's [`Mirror::address`]. Never in a
    /// file; [`Site::public_address`] reads it.
    #[serde(skip)]
    pub version_address: Option<String>,
    /// Which mirror this site was made as by [`Site::version`]; `None` for a site as it is designed, and for its main version. Never in a
    /// file.
    #[serde(skip)]
    pub mirror: Option<String>,
}

fn is_false(value: &bool) -> bool {
    !*value
}

fn is_true(value: &bool) -> bool {
    *value
}

/// Whether `slug` follows the name rule for pages, breakpoints and tokens: non-empty, and only
/// `a-z`, `0-9` and `-`. The one definition; `edit` and `export` use it.
pub fn valid_slug(slug: &str) -> bool {
    !slug.is_empty() && slug.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// One width from which overrides apply, written as `@media (min-width: …)`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Breakpoint {
    pub id: String,
    /// Minimum viewport width in CSS pixels.
    pub min_width: f64,
}

/// One HTML file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Page {
    /// The file name without `.html` (`index` for the home page). Links between pages use it.
    pub slug: String,
    /// The document title, shown in the browser tab and read first by screen readers. On a page that shows data, a name between braces is a
    /// value of the page's ([`page_title`]).
    pub title: String,
    /// The children of `<body>`.
    #[serde(serialize_with = "part::write_placed")]
    pub body: Vec<Element>,
    /// What is around the page's markup in a framework's component file (the imports, state and
    /// the function; the `<script>` block; the front matter), when the page came from one and
    /// WebCraft can't draw it. See [`PageCode`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<PageCode>,
    /// Who may see the page (WC-24a, `docs/design.md` §20.1); `anyone` unless set, and then left out of the file. A static
    /// export can't keep a page private: only `webcraft-cli serve` can.
    #[serde(default, skip_serializing_if = "Access::is_anyone")]
    pub access: Access,
    /// The values the page shows that a flow's answer gives (WC-28a, `docs/design.md` §24.1): at most [`MAX_PAGE_INPUTS`], each a
    /// field as a collection's is. A hole outside a repeat names one. Left out of the file when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub inputs: Vec<Field>,
    /// The collection of an item page, reached at `/<slug>/<id>` and showing that row; its holes name the row's fields. Left out
    /// of the file when `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item: Option<String>,
    /// The page's Atom feed (#203g, `docs/design.md` §37.5), which `serve` answers at `/<slug>.atom`; judged by [`data_pages_ok`]. Left
    /// out of the file when `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub feed: Option<PageFeed>,
}

/// One element on a page.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", try_from = "part::Written")]
pub struct Element {
    /// The shared part this is a copy of (`docs/design.md` §40): the copies are the same on every page, by the rule of [`parts_ok`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub part: Option<String>,
    pub tag: Tag,
    /// The layer name. It names the element's CSS class when the element needs one.
    pub name: String,
    /// Text inside the element, written before its children.
    pub text: Option<String>,
    pub layout: Layout,
    pub width: Length,
    pub height: Length,
    pub style: Style,
    /// Overrides from a breakpoint up, keyed by [`Breakpoint::id`].
    pub at: BTreeMap<String, Overrides>,
    #[serde(serialize_with = "part::write_placed")]
    pub children: Vec<Element>,
    /// Where this element was drawn, when its parent's layout is [`Layout::Free`]; `None`
    /// everywhere else. See [`drawing_ok`] for the rule.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drawn: Option<Rect>,
    /// What the designer asks of the client here (`docs/design.md` §14.3). Live export writes none of
    /// it, and drops an element that is a question.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review: Option<ReviewMark>,
    /// Who may change this element once the site is handed over.
    #[serde(default, skip_serializing_if = "Role::is_free")]
    pub role: Role,
    /// The catalogue entry this element was placed from, on the outermost element of a placed widget
    /// (`docs/design.md` §15.4). It only says what was meant: the rating of the element is the entry's only while
    /// the element still has the entry's structure ([`EntryRef::hash`]), which is checked when a rating is shown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entry: Option<EntryRef>,
    /// The versions of the site that show this element, and what is in it (WC-34, `docs/design.md` §26): [`MAIN`] and mirrors' ids. Empty, the
    /// default, is every version.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shown_on: Vec<String>,
}

/// A link from a placed element to the catalogue entry it came from.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EntryRef {
    /// The entry's id: its folder in `catalogue/`.
    pub id: String,
    /// The structural signature of the entry as it was placed: 64 lowercase hex digits (`webcraft-catalogue`'s
    /// `signature`). A hand-written `entry` on an element of the same structure is the same structure, and was rated.
    pub hash: String,
}

/// A drawn rectangle in CSS pixels, from the top-left corner of the parent's content box.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Element {
    /// An element with no text, normal flow, natural size and no styling.
    pub fn new(tag: Tag, name: impl Into<String>) -> Self {
        Self {
            part: None,
            tag,
            name: name.into(),
            text: None,
            layout: Layout::Flow,
            width: Length::Auto,
            height: Length::Auto,
            style: Style::default(),
            at: BTreeMap::new(),
            children: Vec::new(),
            drawn: None,
            review: None,
            role: Role::Free,
            entry: None,
            shown_on: Vec::new(),
        }
    }

    pub fn with_text(mut self, text: impl Into<String>) -> Self {
        self.text = Some(text.into());
        self
    }

    pub fn with_layout(mut self, layout: Layout) -> Self {
        self.layout = layout;
        self
    }

    pub fn with_children(mut self, children: Vec<Element>) -> Self {
        self.children = children;
        self
    }
}

/// The rows a [`Tag::Select`] offers (WC-38d, `docs/design.md` §39.7): one option for each row of `collection`, which sends the row's id and
/// shows its field `label`, in the order of those words.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SelectRows {
    pub collection: String,
    pub label: String,
}

/// The HTML element. Images must say what they show or that they are decorative; links say where
/// they go. Anything that needs an attribute carries it, so a missing one can't be represented.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "value", rename_all = "camelCase")]
pub enum Tag {
    Header,
    Nav,
    Main,
    Section,
    Article,
    Aside,
    Footer,
    Div,
    /// `h1`–`h6`; levels outside 1–6 are written as the nearest one.
    Heading(u8),
    P,
    Ul,
    Ol,
    Li,
    A {
        href: Href,
    },
    /// A `<button type="button">`.
    Button,
    /// A button that switches the page between light and dark mode, showing `to_dark` in light mode
    /// and `to_light` in dark mode. It holds nothing else. Export writes the switch's script and
    /// rules once for the site (`docs/design.md` §13).
    #[serde(rename_all = "camelCase")]
    ModeSwitch {
        to_dark: String,
        to_light: String,
    },
    Img {
        src: String,
        alt: Alt,
    },
    /// A `<figure>`: an image or diagram with an optional `figcaption`.
    Figure,
    /// A `<figcaption>`, the caption of its parent `figure`.
    Figcaption,
    /// A `<blockquote>`: a quotation from another source.
    Blockquote,
    /// A `<table>`: data laid out in rows and columns.
    Table,
    /// A `<caption>`: the title of its parent `table`.
    Caption,
    /// A `<thead>`: the header rows of a table.
    Thead,
    /// A `<tbody>`: the body rows of a table.
    Tbody,
    /// A `<tr>`: one row of a table.
    Tr,
    /// A `<th>` header cell; `scope` says whether it heads a column or a row.
    Th {
        scope: Scope,
    },
    /// A `<td>`: a data cell.
    Td,
    /// A `<details>`: a disclosure the reader opens and closes. It starts with exactly one `summary`, its
    /// always-visible label, then holds what is shown when it is open (`docs/design.md` §15, WC-17b).
    Details,
    /// A `<summary>`: the label of its parent `details`, and its toggle. It holds text and images, and
    /// stands only directly inside a `details`.
    Summary,
    /// Markdown as the designer wrote it, kept whole as the element's text (issue #185, `docs/design.md` §34). It is flow
    /// content that holds no elements: export reads it with craft-libs' `craft-markdown` and writes headings, paragraphs,
    /// lists, quotes, code, tables, emphasis and links, never raw HTML. [`markdown_ok`] caps its length.
    Markdown {
        /// Which Markdown it is written in; one so far.
        #[serde(default)]
        flavour: MarkdownFlavour,
        /// The hole whose text is read as Markdown when `webcraft-cli serve` draws the page (WC-48, `docs/design.md` §47), in place of the
        /// element's own: what a visitor wrote. It is held to more than a designer's: its headings go under the page's, and its links lead
        /// only to web addresses and the site itself.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        from: Option<String>,
    },
    /// Audio or a video of the site's own files, played by the browser's own player (issue #196, `docs/design.md` §35). Its text is
    /// its title; it holds no elements and stands where a `div` may, never in a link. [`media_ok`] judges every field.
    #[serde(rename_all = "camelCase")]
    Media {
        kind: MediaKind,
        /// Files of the site's folder, in the order the browser tries them.
        sources: Vec<String>,
        /// A picture of the site's folder, shown before a video plays.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        poster: Option<String>,
        /// WebVTT files: captions, subtitles, descriptions, chapters (a video's only).
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        tracks: Vec<MediaTrack>,
        /// A page of the site or a file of its folder that says in words what is heard and seen.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        transcript: Option<Href>,
        /// Whether it starts again when it ends.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        loops: bool,
        /// Whether it holds speech: what the checks for captions, a transcript and descriptions ask (`false`: music, sound, pictures).
        #[serde(default = "yes", skip_serializing_if = "is_yes")]
        speech: bool,
    },
    /// Slides seen one at a time, moved by the visitor and never by themselves (issue #206, `docs/design.md` §36.3). Its text is its
    /// label, spoken and never drawn; its children are the slides, at least [`MIN_SLIDES`] of them. It stands where a `div`
    /// may, never in a link or button and never in another carousel. [`carousel_ok`] judges it.
    Carousel,
    /// A video from another party, the only tag that brings a request to another origin into a page
    /// (`docs/design.md` §15.6). It holds nothing, and only the designer, in WebCraft's window, adds one
    /// (`webcraft-edit`'s `AddThirdParty`). Its fields are judged by [`video_ok`]: the id is the host's own and
    /// nothing else, the title names the player, the poster is a picture of the site's own folder.
    #[serde(rename_all = "camelCase")]
    Video {
        host: VideoHost,
        id: String,
        title: String,
        /// A picture from the site's folder for the poster-first form; never fetched from the host.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        poster: Option<String>,
        load: VideoLoad,
    },
    /// A `<form>` that posts to `action`, a path on the site's own server (`/contact`), or `""` for "not set", which the
    /// check reports. It posts with `method="post"` and needs no script. Controls and labels stand only inside one, and
    /// a form never stands inside another (`docs/design.md` §16.2, WC-13a). Its fields are judged by [`forms_ok`].
    Form {
        #[serde(default)]
        action: String,
        /// The flow of the site's backend this form sends to (`docs/design.md` §18.5): its controls are the flow's trigger
        /// fields. Judged by [`backend_ok`]: it must exist, and be triggered by a form.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        flow: Option<String>,
    },
    /// A `<label>`: the words that name a control. It either wraps its control (the control is its child) or points at
    /// one of its form by the control's `id` (`for`), never free text: [`forms_ok`] refuses a `for` that names nothing.
    Label {
        #[serde(default, rename = "for", skip_serializing_if = "Option::is_none")]
        control: Option<String>,
    },
    /// An `<input>` of a [`InputKind`]. `name` is what the form sends it as; `id` is there only for a label to point at.
    /// Which of the other fields apply depends on the kind ([`input_error`]); the rest are always left out.
    Input {
        kind: InputKind,
        name: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        #[serde(default, skip_serializing_if = "is_false")]
        required: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        placeholder: Option<String>,
        /// The starting value; what a radio or hidden field sends; what a checkbox sends when ticked (`on` if left out).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        value: Option<String>,
        /// The smallest number or day.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        min: Option<String>,
        /// The largest number or day.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max: Option<String>,
        /// The hole the field starts from when `webcraft-cli serve` draws the page (WC-38b, WC-38c), in place of `value`; a radio or
        /// checkbox keeps its `value`, and starts chosen when the hole's says so. So a form on an item page says which row it is about in
        /// a hidden field, and starts with what the row holds. It is sent by a browser like any field: the flow checks it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        from: Option<String>,
    },
    /// A `<textarea>`: several lines of text. Its starting text is `value`; the element has no text of its own.
    Textarea {
        name: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        #[serde(default, skip_serializing_if = "is_false")]
        required: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        placeholder: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        value: Option<String>,
        /// The hole it starts from, in place of `value`, as an input's.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        from: Option<String>,
    },
    /// A `<select>`: a choice among its `option` children.
    Select {
        name: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        #[serde(default, skip_serializing_if = "is_false")]
        required: bool,
        /// The hole whose value is chosen to begin with, as an input's.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        from: Option<String>,
        /// The rows it chooses among when `webcraft-cli serve` draws the page (WC-38d), after its own option, if it has one: the empty one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rows: Option<SelectRows>,
    },
    /// An `<option>` of its parent `select`: the words a reader sees are the element's text, and `value` is what the form
    /// sends. An empty value is no choice made ("Choose one"), and stands first.
    #[serde(rename = "option")]
    SelectOption {
        value: String,
    },
    /// A `<button type="submit">`: sends its form. It stands only inside one and holds text and images.
    Submit,
    /// A button that signs the person out (WC-24d, `docs/design.md` §20.1): export writes it as a form that posts to
    /// `/_webcraft/auth/sign-out`, so it needs no script. It stands where a button does but not inside a form, holds text and
    /// images, and only a site with a way to sign in may publish one ([`crate::sign_out_ok`]).
    SignOut,
    /// Code WebCraft can't draw (a loop, a condition, a component with props), kept as the source
    /// text of a framework. It holds no children and no text: its `source` is all of it. It is
    /// never parsed or run here; see [`IslandSyntax`] and `docs/design.md` §12.5.
    Island {
        syntax: IslandSyntax,
        source: String,
    },
    /// An inline element that `webcraft-cli serve` replaces with a value as text (WC-28a, `docs/design.md` §24.1). It holds
    /// nothing and has no text. Where it names its value is judged by [`data_pages_ok`]; a static export leaves it empty.
    Hole {
        name: String,
        /// Whether the element that holds it is left out when there is no value (WC-38e): "Phone:" with no number after it.
        #[serde(default, skip_serializing_if = "is_false")]
        needed: bool,
        /// Shows nothing, and leaves out the element that holds it unless the value is this (`"is": "Paid"`), isn't (`"isNot"`), or is whoever is
        /// signed in (`"value": "person.id"`): a button for the seller of an order that is paid.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        when: Option<FilterBy>,
    },
    /// How many rows of `collection` there are, or with `sum` what that number field of theirs comes to (WC-38e, `docs/design.md` §39.7), as
    /// text where a hole may stand, but not inside a repeat. `filter` keeps the rows a repeat's would. `webcraft-cli serve` works it out as it
    /// draws the page; a static export leaves it empty.
    Total {
        collection: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        filter: Option<RepeatFilter>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sum: Option<String>,
    },
    /// A container drawn once for each row of `collection`, newest first unless `order` says otherwise (WC-28a). It holds what a
    /// `div` holds; inside it a hole names a field of the row. `filter` keeps the rows whose field equals a page input or a value of its own; `limit`, when
    /// the designer sets one, is the most rows drawn at once (at least 1); left out, every row is drawn. A static export draws its children once, with the holes empty.
    Repeat {
        collection: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        filter: Option<RepeatFilter>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        order: Option<RepeatOrder>,
        /// The most rows drawn at once, the rest a "More" link away; left out, no limit (Nova, 2026-12-23: the only limits are the
        /// machine's). Whoever runs the site may set a limit of their own (`webcraft-cli serve --max-rows`).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        limit: Option<u32>,
        /// Groups the rows by the month of a date field, each group under a heading with the month and year (#206e, `docs/design.md`
        /// §36.4). Judged by [`data_pages_ok`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        group: Option<RepeatGroup>,
        /// The words drawn as a paragraph when there are no rows (WC-38e), on one line.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        empty: Option<String>,
    },
    /// A month of a collection's rows as a calendar (#206f, `docs/design.md` §36.4): a table whose caption is the month, a column
    /// for each weekday, a row for each week, and in each day's cell a link to each row whose `field` falls on it, named by its
    /// `title` and leading to the collection's item page. "Previous month" and "Next month" are links (`?month=2026-11`), so it needs
    /// no script. `webcraft-cli serve` fills it; a static export writes an empty box. It holds nothing and has no text. Judged by
    /// [`data_pages_ok`].
    MonthGrid {
        collection: String,
        /// A required `Date` or `DateTime` field: the day each row is on, in the site's time zone.
        field: String,
        /// A field each row's link is named by.
        title: String,
    },
    /// A part whose fields and words are fixed, and which `webcraft-cli serve` draws for each request (WC-36, `docs/design.md` §48): sign-in,
    /// for one. It holds nothing and has no text; a static export writes an empty box. Judged by [`served_ok`].
    Served {
        part: ServedPart,
    },
}

/// Which cells a header cell (`th`) heads.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Scope {
    /// The cells below it.
    Col,
    /// The cells beside it.
    Row,
}

/// Where a link goes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "value", rename_all = "camelCase")]
pub enum Href {
    /// Another page of this site, by [`Page::slug`].
    Page(String),
    /// Any other address, written as given.
    Url(String),
    /// An address that `webcraft-cli serve` fills in from a hole of this name (WC-28a); only a path on the site or an
    /// `https://` or `http://` address passes there.
    Hole(String),
    /// The address of one row on an item page, `/<page>/<id>`, which `webcraft-cli serve` writes (WC-38b, `docs/design.md` §39.7). `row`
    /// says which row, as a hole there would: `id` for the row where the link stands (left out of the file then), or a reference's
    /// name for the row it refers to. Judged by [`data_pages_ok`]: `page` shows one row of that collection, to everyone who sees the link.
    Row {
        page: String,
        #[serde(default = "own_row", skip_serializing_if = "is_own_row")]
        row: String,
    },
}

impl Href {
    /// The page of this site it goes to, by its slug, if it names one.
    pub fn page(&self) -> Option<&str> {
        match self {
            Href::Page(slug) | Href::Row { page: slug, .. } => Some(slug),
            Href::Url(_) | Href::Hole(_) => None,
        }
    }

    /// [`Href::page`], to change.
    pub fn page_mut(&mut self) -> Option<&mut String> {
        match self {
            Href::Page(slug) | Href::Row { page: slug, .. } => Some(slug),
            Href::Url(_) | Href::Hole(_) => None,
        }
    }
}

/// The name of a row's own id, for a hole or a link.
fn own_row() -> String {
    "id".to_owned()
}

fn is_own_row(row: &str) -> bool {
    row == "id"
}

fn yes() -> bool {
    true
}

#[allow(clippy::trivially_copy_pass_by_ref)] // serde's `skip_serializing_if` passes a reference.
fn is_yes(b: &bool) -> bool {
    *b
}

/// The Markdown a [`Tag::Markdown`] is written in (`docs/design.md` §34.2). A word this release doesn't know fails the
/// parse, so an older build refuses a newer flavour instead of reading it as another.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MarkdownFlavour {
    /// CommonMark with GitHub's tables and strikethrough: what GitHub, Hugo, Eleventy, Astro and Zola read.
    #[default]
    Gfm,
}

/// The longest Markdown one element holds, in bytes: a long article, well under what a page should carry.
pub const MAX_MARKDOWN_BYTES: usize = 256 * 1024;

/// The first Markdown element of `site` longer than [`MAX_MARKDOWN_BYTES`], as a sentence. Every page is walked with an explicit
/// stack, so a deep tree can't overflow it.
pub fn markdown_ok(site: &Site) -> Result<(), String> {
    for page in &site.pages {
        let mut stack: Vec<&Element> = page.body.iter().collect();
        while let Some(el) = stack.pop() {
            if matches!(el.tag, Tag::Markdown { .. }) {
                let len = el.text.as_deref().map_or(0, str::len);
                if len > MAX_MARKDOWN_BYTES {
                    return Err(format!(
                        "the Markdown {:?} on page {:?} is {len} bytes; one Markdown element holds at most {MAX_MARKDOWN_BYTES}",
                        el.name, page.slug
                    ));
                }
            }
            stack.extend(el.children.iter());
        }
    }
    Ok(())
}

/// Whether `site` has a Markdown element anywhere: such a file is written as version 2 ([`file::file_version`]).
pub fn site_has_markdown(site: &Site) -> bool {
    site.pages.iter().any(|page| {
        let mut stack: Vec<&Element> = page.body.iter().collect();
        while let Some(el) = stack.pop() {
            if matches!(el.tag, Tag::Markdown { .. }) {
                return true;
            }
            stack.extend(el.children.iter());
        }
        false
    })
}

/// An image's text alternative.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "value", rename_all = "camelCase")]
pub enum Alt {
    /// What the image shows, for people who can't see it.
    Text(String),
    /// The image adds nothing the text doesn't say (`alt=""`).
    Decorative,
}

impl Alt {
    /// The words of the `alt` attribute.
    pub fn words(&self) -> &str {
        match self {
            Alt::Text(t) => t,
            Alt::Decorative => "",
        }
    }
}

/// How an element lays out its children.
#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
#[serde(tag = "type", content = "value", rename_all = "camelCase")]
pub enum Layout {
    /// Normal flow: blocks stack, text wraps. Nothing is written.
    #[default]
    Flow,
    /// A row or column of children (flexbox).
    Stack(Stack),
    /// A grid of tracks.
    Grid(Grid),
    /// Drawn, not laid out yet: the children carry [`Element::drawn`] rectangles. Export refuses
    /// it; Lay out turns it into one of the layouts above.
    Free,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Stack {
    pub direction: Direction,
    pub gap: f64,
    pub wrap: bool,
    /// Padding `[top, right, bottom, left]` in CSS pixels.
    pub padding: [f64; 4],
    pub main: Align,
    pub cross: Align,
}

impl Default for Stack {
    fn default() -> Self {
        Self { direction: Direction::Column, gap: 0.0, wrap: false, padding: [0.0; 4], main: Align::Start, cross: Align::Stretch }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Direction {
    Row,
    Column,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Align {
    Start,
    Center,
    End,
    Stretch,
    SpaceBetween,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Grid {
    pub columns: Vec<Track>,
    pub gap: f64,
    /// Padding `[top, right, bottom, left]` in CSS pixels.
    pub padding: [f64; 4],
}

/// A grid column.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "value", rename_all = "camelCase")]
pub enum Track {
    /// A share of the free space (`fr`).
    Fr(f64),
    Px(f64),
    /// As wide as its content.
    Auto,
}

/// A width or height.
#[derive(Clone, Copy, Debug, PartialEq, Default, Serialize, Deserialize)]
#[serde(tag = "type", content = "value", rename_all = "camelCase")]
pub enum Length {
    /// The element's natural size (hug its contents). Nothing is written.
    #[default]
    Auto,
    /// Fill the parent.
    Fill,
    Px(f64),
    /// Fill the parent up to this many CSS pixels (`max-width`), so lines stay readable.
    Max(f64),
}

/// Visual styling. Only what the slice needs so far; the rest arrives with the design panels.
#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Style {
    /// The background: a colour or a token of the site.
    pub background: Option<Paint>,
    /// The text colour, inherited by the element's children.
    pub color: Option<Paint>,
    /// Font size in CSS pixels; written in `rem` (16 px each) so it follows the reader's setting.
    pub font_size: Option<f64>,
    /// A font of the site, by id. Inherited.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font: Option<String>,
    /// 1–1000; 700 is bold. Inherited.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weight: Option<u16>,
    /// A multiple of the font size, above 0 and at most 10. Inherited.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line_height: Option<f64>,
    /// In `em`, −1 to 1. Inherited.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub letter_spacing: Option<f64>,
    /// How the text is cased when shown; the text itself stays as typed. Inherited.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub case: Option<Case>,
    /// Which side its lines stand against. Inherited; a header cell of a table has its own, the middle, as browsers give it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub align: Option<TextAlign>,
}

/// What a breakpoint changes. `None` keeps the value from below.
#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Overrides {
    pub layout: Option<Layout>,
    pub width: Option<Length>,
}
