//! The parts that `serve` draws on a designer's page (WC-36, `docs/design.md` §48): which page has which, what each shows to whoever asks, and
//! the way back to the page after a form of a part was sent.
//!
//! **What was typed.** A form that comes back keeps the name and the code, in the answer to the browser that sent them and nowhere else: that
//! answer is kept by nobody (`no-store`), and a password is never in it ([`webcraft_export::served::Field::password`] has nowhere to put one).
//!
//! **The page a form came from** is a name in the form, so anyone can write another there. It is only ever looked up among the site's pages that
//! have the part, and the page's own gate is asked before it is drawn.

use std::collections::BTreeMap;

use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::Response;
use webcraft_export::accounts::{self, Sent};
use webcraft_export::fill::PageFill;
use webcraft_export::served::{Block, Form, has_error, lines};
use webcraft_model::{ServedPart, Site, served_parts};

use crate::app::{AppState, own_page, respond};
use crate::auth::{Auth, Gate, PREFIX, random_token};
use crate::local;
use crate::render::{Target, page};

/// Where the parts of the site stand.
#[derive(Default)]
pub struct Places {
    /// The first page that anyone may read with each part.
    first: BTreeMap<ServedPart, String>,
}

impl Places {
    pub fn new(site: &Site) -> Self {
        let mut first = BTreeMap::new();
        for page in site.pages.iter().filter(|p| p.access.is_anyone()) {
            for (_, part) in served_parts(page) {
                first.entry(part).or_insert_with(|| page.slug.clone());
            }
        }
        Self { first }
    }

    /// The address of the site's own page for `part`, if it has one, which leads to `next` afterwards.
    pub fn address(&self, part: ServedPart, next: &str) -> Option<String> {
        Some(format!("/{}.html?next={}", self.first.get(&part)?, encoded(next)))
    }
}

pub fn encoded(text: &str) -> String {
    form_urlencoded::byte_serialize(text.as_bytes()).collect()
}

/// What a request brings to the parts of the page it gets.
pub struct Visit<'a> {
    pub headers: &'a HeaderMap,
    /// Where a person goes once they are signed in: a path on the site.
    pub next: String,
    /// The answer to the form that was sent to a part of the page, if this is one.
    pub said: Option<&'a Said>,
}

/// The answer to a form that was sent to a part, or to a plain page of `serve`'s own.
pub struct Said {
    /// `None` for a page that is no part yet.
    pub part: Option<ServedPart>,
    pub status: StatusCode,
    pub title: String,
    pub blocks: Vec<Block>,
    /// The token of the form that comes back. `None` when what was asked is done: the page then shows this and none of its other parts, which
    /// are for someone who isn't signed in.
    pub token: Option<Token>,
}

/// The value a form must send back, and the cookie that says so ([`crate::local`]): this browser's own when it has one, whose ten minutes start
/// again.
#[derive(Clone)]
pub struct Token {
    pub value: String,
    pub cookie: HeaderValue,
}

impl Token {
    pub fn of(auth: &Auth, headers: &HeaderMap) -> Option<Self> {
        let value = auth.signin_token(headers).or_else(|| random_token().ok())?;
        let cookie = auth.signin_cookie_value(&value);
        Some(Self { value, cookie })
    }
}

/// Puts into `fill` what the parts `on` this page show, and says which cookie goes with them.
pub async fn show(st: &AppState, slug: &str, on: &[(Vec<usize>, ServedPart)], visit: &Visit<'_>, fill: &mut PageFill) -> Option<HeaderValue> {
    if let Some(said) = visit.said {
        if has_error(&said.blocks) {
            fill.title = format!("Error: {}", fill.title);
        }
        fill.served.extend(on.iter().filter(|(_, part)| Some(*part) == said.part).map(|(path, _)| (path.clone(), said.blocks.clone())));
    }
    let auth = st.auth.as_ref()?;
    let token = match visit.said {
        Some(said) => said.token.clone()?,
        None => Token::of(auth, visit.headers)?,
    };
    for (path, part) in on {
        if !fill.served.contains_key(path) {
            fill.served.insert(path.clone(), blocks(st, auth, *part, slug, &token.value, visit).await);
        }
    }
    Some(token.cookie)
}

/// Every way to sign in: the form for the site's own accounts, if it has them, and a link for each other provider.
pub fn sign_in(auth: &Auth, sent: &Sent<'_>, note: Option<&str>) -> Vec<Block> {
    let mut out = auth.local.as_ref().map(|_| accounts::sign_in(sent, note)).unwrap_or_default();
    let others: Vec<_> =
        auth.oidc.providers.iter().map(|p| (format!("{PREFIX}start/{}?next={}", p.id, encoded(sent.next)), p.label.clone())).collect();
    if !others.is_empty() {
        out.push(Block::Links(others));
    }
    out
}

/// What `part` shows on the page `slug` to someone who opens it.
async fn blocks(st: &AppState, auth: &Auth, part: ServedPart, slug: &str, token: &str, visit: &Visit<'_>) -> Vec<Block> {
    let local = auth.local.as_ref();
    let leads = local::leads(st, &visit.next);
    let sign_up = local.map(|l| l.sign_up).unwrap_or_default();
    let sent = Sent { token, next: &visit.next, page: Some(slug), typed: None, sign_up, leads: &leads };
    if part.is_before_sign_in()
        && let Ok(Some(person)) = auth.person(st, visit.headers).await
    {
        let who = if person.name.is_empty() { "You are signed in.".to_owned() } else { format!("You are signed in as {}.", person.name) };
        let id = format!("{}-out", part.id());
        let out = Form { id, action: format!("{PREFIX}sign-out"), button: "Sign out".into(), ..Form::default() };
        return vec![Block::Say(who), Block::Links(vec![(visit.next.clone(), "Go on".into())]), Block::Form(out)];
    }
    match part {
        ServedPart::SignIn => sign_in(auth, &sent, None),
        ServedPart::SignUp => local.map(|_| accounts::sign_up(&sent, None, &[])).unwrap_or_default(),
    }
}

/// The answer to a form: on the page it was sent from when `from` names one of the site's that has the part and that this person may see, else
/// on a plain page of `serve`'s own.
pub async fn answer(st: &AppState, auth: &Auth, headers: &HeaderMap, from: &str, next: &str, said: Said) -> Response {
    let on = st.site.pages.iter().find(|p| p.slug == from && served_parts(p).iter().any(|(_, part)| Some(*part) == said.part));
    if let Some(on) = on
        && let Gate::Open(who) = auth.gate(st, headers, &on.access).await
    {
        let target = Target { slug: on.slug.clone(), id: None };
        let visit = Visit { headers, next: next.to_owned(), said: Some(&said) };
        let r = page(st, &target, None, &BTreeMap::new(), who.as_ref(), &visit, false).await;
        // A recovery code is shown once: a page that couldn't be drawn doesn't take it along.
        if r.status() == said.status {
            return r;
        }
    }
    plain(st, &said)
}

/// What is `said`, on a plain page of `serve`'s own.
pub fn plain(st: &AppState, said: &Said) -> Response {
    let title = if has_error(&said.blocks) { format!("Error: {}", said.title) } else { said.title.clone() };
    let body = own_page(&st.site.lang, st.files.has("/style.css"), &title, &(lines(&said.blocks).join("\n") + "\n"));
    let mut r = respond(said.status, "text/html; charset=utf-8", body);
    r.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    if let Some(token) = &said.token {
        r.headers_mut().append(header::SET_COOKIE, token.cookie.clone());
    }
    r
}
