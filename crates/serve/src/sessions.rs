//! The list of the places where a person is signed in (WC-36c, `docs/design.md` §48.5), at `/_webcraft/auth/sessions` and in the part
//! [`ServedPart::Sessions`], and the forms that sign one of them out, or all but the one that asks.
//!
//! - **By day only.** `serve` keeps no address and no browser's name of a session, and the list doesn't change that. The day is in the site's
//!   language and time zone.
//! - **A form names a session by a handle**: a hash of the form's token and the session's own hash. It is looked for among the sessions of the person
//!   who asks and nowhere else, so it is of no use to anyone else, and it says nothing about the session.
//! - **No password is asked for.** Signing out gives nobody anything, and someone who fears a stolen device shouldn't have to look for one.

use std::sync::Arc;

use axum::extract::Request;
use axum::http::{HeaderMap, Method, StatusCode};
use axum::response::Response;
use chrono::Utc;
use subtle::ConstantTimeEq;
use webcraft_export::accounts::{self, OTHERS, Place, Sent};
use webcraft_export::served::Block;
use webcraft_model::ServedPart;

use crate::app::AppState;
use crate::auth::{Auth, safe_next};
use crate::local::{busy, keeps, leads, sign_in_first, signed_in_local};
use crate::parts::{self, Said, Token};
use crate::people::{self, Person};
use crate::store::{Db, DbFault};

const TITLE: &str = "Where you are signed in";

fn handle_of(token: &str, hash: &str) -> String {
    people::hash_token(&format!("{token}\n{hash}"))
}

/// The list for `person`, whose forms carry the token of `sent`.
pub async fn blocks(st: &AppState, auth: &Auth, headers: &HeaderMap, person: &Person, sent: &Sent<'_>) -> Result<Vec<Block>, DbFault> {
    let db = st.db.as_ref().ok_or(DbFault::Other)?;
    let here = auth.session_token(headers).map(|t| people::hash_token(&t)).unwrap_or_default();
    let found = people::sessions_of(db, &person.id, &here, Utc::now().timestamp()).await?;
    let providers = &st.site.backend.auth;
    let day = |unix| st.data.day_in_words(unix).unwrap_or_default();
    let places: Vec<Place> = found
        .iter()
        .map(|s| Place {
            handle: (s.hash != here).then(|| handle_of(sent.token, &s.hash)),
            since: day(s.created),
            used: day(s.last_used),
            with: providers.iter().find(|p| p.id == s.provider && providers.len() > 1).map(|p| p.label.clone()),
        })
        .collect();
    Ok(accounts::sessions(sent, &places, keeps(st, person).await?))
}

/// Signs out what `end` names, and says so.
async fn end(db: &Db, person: &Person, here: &str, token: &str, end: &str) -> Result<&'static str, DbFault> {
    if end == OTHERS {
        let mut conn = db.pool().acquire().await.map_err(|e| crate::store::fault(&e))?;
        people::sessions_end(&mut conn, &person.id, Some(here)).await?;
        return Ok("You are signed out everywhere but here");
    }
    let found = people::sessions_of(db, &person.id, here, Utc::now().timestamp()).await?;
    let named = found.iter().find(|s| s.hash != here && bool::from(handle_of(token, &s.hash).as_bytes().ct_eq(end.as_bytes())));
    let Some(named) = named else { return Ok("That place was signed out already") };
    people::session_delete(db, &named.hash).await?;
    Ok("That place is signed out")
}

/// `/_webcraft/auth/sessions`.
pub async fn handle(st: &Arc<AppState>, auth: &Auth, peer: crate::rate::Peer, req: Request, next: &str) -> Response {
    let headers = req.headers().clone();
    let which = ServedPart::Sessions.id();
    let post = req.method() == Method::POST;
    let (fields, token_ok) = if post {
        match parts::receive(st, auth, peer, req).await {
            Ok(both) => both,
            Err(answer) => return *answer,
        }
    } else {
        Default::default()
    };
    let get = |field: &str| fields.get(field).map_or("", String::as_str);
    let next = if post { safe_next(fields.get("next").map(String::as_str), &st.limits) } else { next.to_owned() };
    let (Some(db), Some(token)) = (st.db.as_ref(), Token::of(auth, &headers)) else { return busy() };
    let Some((person, session)) = signed_in_local(st, auth, &headers).await else { return sign_in_first(st, which, &next) };
    let done = match post {
        false => None,
        true if !token_ok => Some("This list was open for a long time, so nothing was done. Look at it again"),
        true => match end(db, &person, &people::hash_token(&session), get("t"), get("end")).await {
            Ok(done) => Some(done),
            Err(_) => {
                st.log("sign-in: the database couldn't end a session");
                return busy();
            }
        },
    };
    let page = Some(get("page")).filter(|p| !p.is_empty());
    let leads = leads(st, &next);
    let sent = Sent { token: &token.value, next: &next, page, typed: None, who: None, sign_up: Default::default(), leads: &leads };
    let Ok(blocks) = blocks(st, auth, &headers, &person, &sent).await else { return busy() };
    let said = Said {
        part: Some(ServedPart::Sessions),
        status: StatusCode::OK,
        title: done.unwrap_or(TITLE).to_owned(),
        blocks,
        done: done.is_some(),
        token: Some(token),
    };
    if post { parts::answer(st, auth, &headers, get("page"), &next, said).await } else { parts::plain(st, &said) }
}
