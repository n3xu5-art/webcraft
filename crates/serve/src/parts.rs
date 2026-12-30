//! The parts that `serve` draws on a designer's page (WC-36, `docs/design.md` §48): which page has which, what each shows to whoever asks, and
//! the way back to the page after a form of a part was sent.
//!
//! **What was typed.** A form that comes back keeps the name and the code, in the answer to the browser that sent them and nowhere else: that
//! answer is kept by nobody (`no-store`), and a password is never in it ([`webcraft_export::served::Field::password`] has nowhere to put one).
//!
//! **The page a form came from** is a name in the form, so anyone can write another there. It is only ever looked up among the site's pages that
//! have the part, and the page's own gate is asked before it is drawn.

use std::collections::{BTreeMap, HashMap};
use std::time::Instant;

use axum::body::to_bytes;
use axum::extract::Request;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::Response;
use subtle::ConstantTimeEq;
use webcraft_export::accounts::{self, Sent};
use webcraft_export::canary::canary;
use webcraft_export::fill::PageFill;
use webcraft_export::sealed::{Key, sealed};
use webcraft_export::served::{Block, Form, has_error, lines};
use webcraft_model::{Access, ServedPart, Site, sealed_to, served_parts};

use crate::app::{AppState, own_page, respond};
use crate::auth::{Auth, Gate, PREFIX, random_token, sign_in_address};
use crate::canary::Which;
use crate::local;
use crate::people::hash_token;
use crate::render::{Target, page};
use crate::sessions;

/// Where the parts of the site stand.
#[derive(Default)]
pub struct Places {
    /// The first page with each part that whoever needs the part may read: anyone, or anyone who is signed in for a part about their account.
    first: BTreeMap<ServedPart, String>,
}

impl Places {
    pub fn new(site: &Site) -> Self {
        let mut first = BTreeMap::new();
        for page in &site.pages {
            for (_, part) in served_parts(page) {
                if page.access.is_anyone() || (page.access == Access::SignedIn && !part.is_before_sign_in()) {
                    first.entry(part).or_insert_with(|| page.slug.clone());
                }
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
    /// Whether what was asked is done, which `title` then says and the page says first.
    pub done: bool,
    /// The token of the form that comes back. `None` when what was asked is done: the page then shows this and none of its other parts, whose forms
    /// would need one.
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
        let mut blocks = said.blocks.clone();
        if said.done {
            // What was done comes first, in the page's title for whoever hears the page and in the part for whoever sees it.
            fill.title = format!("{}: {}", said.title, fill.title);
            blocks.insert(0, Block::Done(format!("{}.", said.title)));
        }
        fill.served.extend(on.iter().filter(|(_, part)| Some(*part) == said.part).map(|(path, _)| (path.clone(), blocks.clone())));
    }
    for (path, part) in on.iter().filter(|(_, part)| !part.is_about_signing_in()) {
        fill.served.insert(path.clone(), told(st, slug, *part).await);
    }
    // Only a page with a form for signing in or an account sets a cookie.
    if !on.iter().any(|(_, part)| part.is_about_signing_in()) {
        return None;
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

/// What a part says that is about no person: the operator's canary, or the keys that the forms of the page `slug` are sealed to.
async fn told(st: &AppState, slug: &str, part: ServedPart) -> Vec<Block> {
    if part == ServedPart::Canary {
        return canary(&st.canary.said(|at| st.data.day_in_words(at)).await, Which::Canary.path());
    }
    let page = st.site.pages.iter().find(|p| p.slug == slug);
    let Some(Ok(list)) = page.map(|page| sealed_to(&st.site, page)) else { return Vec::new() };
    let keys = st.sealing.usable(list).await;
    // A key can no longer be used at its end, so its last day is that of the second before.
    let ends = |end: Option<i64>| end.and_then(|end| st.data.day_in_words(end.saturating_sub(1)));
    let keys: Option<Vec<Key>> = keys.map(|keys| keys.into_iter().map(|(fingerprint, end)| Key { fingerprint, ends: ends(end) }).collect());
    sealed(keys.as_deref(), part == ServedPart::SealedKeys)
}

fn not_now() -> Vec<Block> {
    vec![Block::Say("This isn't available just now. Please try again in a moment.".to_owned())]
}

/// Reads a form that was sent: its fields, and whether its token is this browser's sign-in cookie, which a form posted from another site, or
/// planted, doesn't have. Else the answer that refuses it.
pub async fn receive(st: &AppState, auth: &Auth, peer: crate::rate::Peer, req: Request) -> Result<(HashMap<String, String>, bool), Box<Response>> {
    let refuse = |status, title, why| Err(Box::new(crate::app::error(false, status, title, None, why)));
    if !st.limiter.allow(peer, Instant::now()) {
        return refuse(StatusCode::TOO_MANY_REQUESTS, "Slow down", "Too many requests from here. Wait a moment and try again.");
    }
    let headers = req.headers().clone();
    if !auth.same_origin(&headers) {
        return Err(Box::new(crate::auth::cross_site(false)));
    }
    let Ok(bytes) = to_bytes(req.into_body(), crate::Limits::count(st.limits.sign_in_form_bytes)).await else {
        return refuse(StatusCode::PAYLOAD_TOO_LARGE, "That is too big", "That form is larger than it can be.");
    };
    let fields: HashMap<String, String> =
        form_urlencoded::parse(&bytes).take(crate::Limits::count(st.limits.request_fields)).map(|(k, v)| (k.into_owned(), v.into_owned())).collect();
    let sent = fields.get("t").map_or("", String::as_str);
    let token_ok = auth.signin_token(&headers).is_some_and(|cookie| bool::from(hash_token(&cookie).as_bytes().ct_eq(hash_token(sent).as_bytes())));
    Ok((fields, token_ok))
}

/// What `part` shows on the page `slug` to someone who opens it.
async fn blocks(st: &AppState, auth: &Auth, part: ServedPart, slug: &str, token: &str, visit: &Visit<'_>) -> Vec<Block> {
    let local = auth.local.as_ref();
    let leads = local::leads(st, &visit.next);
    let sign_up = local.map(|l| l.sign_up).unwrap_or_default();
    let person = auth.person(st, visit.headers).await.ok().flatten();
    let who = person.as_ref().map(|p| p.name.clone());
    let sent = Sent { token, next: &visit.next, page: Some(slug), typed: None, who: who.as_deref(), sign_up, leads: &leads };
    let kept = match &person {
        Some(person) => local::keeps(st, person).await,
        None => Ok(false),
    };
    match (part, person) {
        (ServedPart::SignIn | ServedPart::SignUp | ServedPart::Recover, Some(person)) => {
            let who = if person.name.is_empty() { "You are signed in.".to_owned() } else { format!("You are signed in as {}.", person.name) };
            let mut links = vec![(visit.next.clone(), "Go on".to_owned())];
            if part == ServedPart::SignIn {
                links.push((leads("sessions"), "See where you are signed in".to_owned()));
            }
            if part == ServedPart::SignIn && kept.is_ok_and(|kept| kept) {
                links.push((leads("password"), "Change your password".to_owned()));
                links.push((leads("recovery-code"), "Make a new recovery code".to_owned()));
            }
            let id = format!("{}-out", part.id());
            let out = Form { id, action: format!("{PREFIX}sign-out"), button: "Sign out".into(), ..Form::default() };
            let mut blocks = vec![Block::Say(who), Block::Links(links)];
            if part == ServedPart::Recover {
                blocks.push(Block::Say("To use a recovery code, sign out first.".to_owned()));
            }
            blocks.push(Block::Form(out));
            blocks
        }
        (ServedPart::SignIn, None) => sign_in(auth, &sent, None),
        (ServedPart::SignUp, None) => local.map(|_| accounts::sign_up(&sent, None, &[])).unwrap_or_default(),
        (ServedPart::Recover, None) => local.map(|_| accounts::recover(&sent, None, &[])).unwrap_or_default(),
        (ServedPart::Password | ServedPart::RecoveryCode | ServedPart::Sessions, None) => {
            let to = sign_in_address(st, &format!("/{slug}.html"));
            vec![Block::Say("This is for people who are signed in.".to_owned()), Block::Links(vec![(to, "Sign in".to_owned())])]
        }
        // Drawn before anything about signing in is asked ([`show`]).
        (ServedPart::Sealed | ServedPart::SealedKeys | ServedPart::Canary, _) => told(st, slug, part).await,
        (ServedPart::Sessions, Some(person)) => sessions::blocks(st, auth, visit.headers, &person, &sent).await.unwrap_or_else(|_| not_now()),
        (ServedPart::Password | ServedPart::RecoveryCode, Some(_)) => match kept {
            Ok(true) if part == ServedPart::Password => accounts::password(&sent, None, &[]),
            Ok(true) => accounts::recovery_code(&sent, None, &[]),
            Ok(false) => vec![Block::Say(accounts::ELSEWHERE.to_owned())],
            Err(_) => not_now(),
        },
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
