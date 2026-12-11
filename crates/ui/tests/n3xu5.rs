//! n3xu5 member sites in the Publish area (WC-16g), by keyboard and by what the accessibility tree says: Connect gains n3xu5
//! (the sign-in address folded under Advanced; **Sign in with n3xu5** opens the browser and comes back with the chosen site), a
//! draft, and going live as a request that an owner decides on n3xu5.art. Against a stand-in n3xu5 on this machine; the test
//! acts as the browser, and no real address is ever opened.

mod common;

#[path = "../../publish/tests/n3xu5_server/mod.rs"]
mod n3xu5_server;
#[path = "../../publish/tests/standin/mod.rs"]
mod standin;

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::rc::Rc;
use std::time::Duration;

use common::{Log, editor, focused_role, press, tree_text};
use egui::accesskit::Role;
use egui::{Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use n3xu5_server::{SITE, Shared, TOKEN, pair};
use serde_json::json;
use webcraft_edit::Document;
use webcraft_model::{Element, HostRef, Page, Site, Tag, Theme};
use webcraft_publish::{TokenStore, secrets};
use webcraft_ui::{App, CommandRef};

fn site() -> Site {
    Site {
        fonts: Vec::new(),
        handover: false,
        designer: None,
        handover_note: None,
        backend: Default::default(),
        profile: Default::default(),
        canary_days: webcraft_model::DEFAULT_CANARY_DAYS,
        mirrors: Vec::new(),
        mirror: None,
        host: None,
        name: "Chair Co.".into(),
        lang: "en".into(),
        pages: vec![Page {
            slug: "index".into(),
            title: "Home".into(),
            body: vec![Element::new(Tag::Heading(1), "Headline").with_text("Chairs")],
            code: None,
            access: Default::default(),
            inputs: Vec::new(),
            item: None,
        }],
        breakpoints: Vec::new(),
        tokens: Vec::new(),
        theme: Theme::default(),
    }
}

fn status(harness: &Harness<'_, App>) -> String {
    harness.state().status().to_owned()
}

fn click(harness: &mut Harness<'_, App>, label: &str) {
    harness.get_by_role_and_label(Role::Button, label).click();
    harness.run_steps(4);
}

fn enabled(harness: &Harness<'_, App>, label: &str) -> bool {
    !harness.get_by_role_and_label(Role::Button, label).accesskit_node().is_disabled()
}

/// Replaces what a text field holds with `text`, by keyboard.
fn type_over(harness: &mut Harness<'_, App>, label: &str, text: &str) {
    harness.get_by_role_and_label(Role::TextInput, label).focus();
    harness.run();
    harness.event(egui::Event::Key { key: Key::A, physical_key: Some(Key::A), pressed: true, repeat: false, modifiers: Modifiers::COMMAND });
    harness.event(egui::Event::Text(text.to_owned()));
    harness.run();
}

/// A browser that answers n3xu5's redirect with the code, on a thread, and remembers each address it was given.
fn browser(opened: Rc<RefCell<Vec<String>>>) -> impl Fn(&str) -> Result<(), String> + Send + Sync + 'static {
    let _ = opened;
    move |address: &str| {
        let url = url::Url::parse(address).map_err(|e| e.to_string())?;
        let q: BTreeMap<String, String> = url.query_pairs().map(|(k, v)| (k.into_owned(), v.into_owned())).collect();
        let redirect = url::Url::parse(&q["redirect_uri"]).map_err(|e| e.to_string())?;
        let addr = format!("{}:{}", redirect.host_str().unwrap_or_default(), redirect.port().unwrap_or(0));
        let state = q["state"].clone();
        std::thread::spawn(move || {
            let mut stream = TcpStream::connect(&addr).expect("connect");
            write!(stream, "GET /callback?code=the-code&state={state} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n").expect("write");
            let mut text = String::new();
            let _ = stream.read_to_string(&mut text);
        });
        Ok(())
    }
}

/// An editor with no host, a stand-in n3xu5, and the Publish area showing.
fn start() -> (Harness<'static, App>, Rc<RefCell<Log>>, standin::Server, Shared) {
    let (w, server) = pair();
    let (mut harness, log) = editor();
    harness.state_mut().open_document(Document::new(site()), None);
    let endpoints = webcraft_publish::cloudflare::Endpoints::stand_in(&server.base)
        .expect("stand-in")
        .with_browser(browser(Rc::default()))
        .with_sign_in_wait(Duration::from_secs(20));
    log.borrow_mut().endpoints = Some(endpoints);
    let ctx = harness.ctx.clone();
    harness.state_mut().run_command(&ctx, &CommandRef::new("view.publish"));
    harness.run();
    (harness, log, server, w)
}

fn connect_n3xu5(harness: &mut Harness<'_, App>, server: &standin::Server) {
    click(harness, "Connect a host…");
    harness.get_by_role_and_label(Role::RadioButton, "n3xu5").click();
    harness.run_steps(2);
    harness.get_by_label("Advanced").click();
    harness.run_steps(2);
    type_over(harness, "Sign-in address", &server.base);
    type_over(harness, "n3xu5 address", &server.base);
    click(harness, "Sign in with n3xu5");
    assert!(status(harness).starts_with("You are signed in to n3xu5 and can reach the site Chair Co"), "{}", status(harness));
    click(harness, "Connect");
}

#[test]
fn connect_offers_n3xu5_with_the_sign_in_address_folded_under_advanced_and_signs_in_by_keyboard() {
    let (mut harness, log, server, _w) = start();
    click(&mut harness, "Connect a host…");
    harness.get_by_role_and_label(Role::RadioButton, "n3xu5").click();
    harness.run_steps(2);
    // The help says what the person needs to know before they sign in.
    harness.get_by_label_contains("A draft's link is private to whoever has it");
    harness.get_by_label_contains("approved on n3xu5.art by an owner");
    // The addresses are folded: not in the tree until Advanced is opened, and then they are pre-filled.
    assert!(harness.query_by_role_and_label(Role::TextInput, "Sign-in address").is_none());
    harness.get_by_label("Advanced").click();
    harness.run_steps(2);
    assert_eq!(harness.get_by_role_and_label(Role::TextInput, "Sign-in address").accesskit_node().value().as_deref(), Some("https://sso.n3xu5.art"));
    assert_eq!(harness.get_by_role_and_label(Role::TextInput, "n3xu5 address").accesskit_node().value().as_deref(), Some("https://n3xu5.art"));
    // n3xu5 has no shared word, and the button is the sign-in, not a test.
    assert!(harness.query_by_role_and_label(Role::TextInput, "Shared word (optional)").is_none());
    assert!(harness.query_by_role_and_label(Role::Button, "Test the connection").is_none());
    assert!(!enabled(&harness, "Connect"));

    type_over(&mut harness, "Sign-in address", &server.base);
    type_over(&mut harness, "n3xu5 address", &server.base);
    // Tab to the sign-in button and press it.
    for _ in 0..24 {
        if focused_role(&harness) == Some((Role::Button, "Sign in with n3xu5".to_owned())) {
            break;
        }
        press(&mut harness, Key::Tab);
    }
    assert_eq!(focused_role(&harness), Some((Role::Button, "Sign in with n3xu5".to_owned())));
    press(&mut harness, Key::Enter);
    harness.run_steps(4);
    assert!(status(&harness).contains("Chair Co"), "{}", status(&harness));
    harness.get_by_label("The sign-in is kept in the keychain.");
    assert!(enabled(&harness, "Connect"));
    assert_eq!(log.borrow().keychain.count(), 2, "the token and when it ends");
    assert!(!tree_text(&harness).contains(TOKEN));
    click(&mut harness, "Connect");
    let host = harness.state().document().site().host.clone().expect("host");
    assert!(matches!(&host, HostRef::N3xu5 { site, name, .. } if *site == SITE && name == "Chair Co"), "{host:?}");
    assert_eq!(host.public(), Some("https://chair.doug.n3xu5.art/"), "n3xu5 says where the site is, and Connect keeps it");
    harness.get_by_label_contains("Published to n3xu5, the site Chair Co");
    let file = harness.state().document().to_json().expect("json");
    assert!(!file.contains(TOKEN));
    // Typing in the dialog after the sign-in would have meant signing in again: Escape took none of it back.
    assert_eq!(log.borrow().published.iter().filter(|k| **k == "connect").count(), 1);
    // The sign-in again button is there, and the notes button, since n3xu5 keeps notes.
    harness.get_by_role_and_label(Role::Button, "Sign in to n3xu5 again");
    harness.get_by_role_and_label(Role::Button, "Get notes");
    harness.get_by_label_contains("Making a draft live is approved on n3xu5.art by an owner of the site");
}

#[test]
fn cancelling_the_connect_dialog_removes_what_the_sign_in_kept() {
    let (mut harness, log, server, _w) = start();
    click(&mut harness, "Connect a host…");
    harness.get_by_role_and_label(Role::RadioButton, "n3xu5").click();
    harness.run_steps(2);
    harness.get_by_label("Advanced").click();
    harness.run_steps(2);
    type_over(&mut harness, "Sign-in address", &server.base);
    type_over(&mut harness, "n3xu5 address", &server.base);
    click(&mut harness, "Sign in with n3xu5");
    assert_eq!(log.borrow().keychain.count(), 2);
    press(&mut harness, Key::Escape);
    harness.run_steps(3);
    assert_eq!(log.borrow().keychain.count(), 0, "a token that wasn't kept as a host is removed again");
    assert!(harness.state().document().site().host.is_none());
}

fn drafted(harness: &mut Harness<'_, App>, w: &Shared) {
    w.lock().expect("lock").versions =
        vec![json!({"version": 41, "kind": "draft", "state": "draft", "label": "x", "made_at": 1_700_000_000i64, "live_from": null})];
    click(harness, "Make a draft");
    assert!(status(harness).starts_with("Made draft 41. Its link: https://abcdefghijklmnopqrstuvwxyz.drafts.n3xu5.art/"), "{}", status(harness));
    harness.run_steps(4);
}

fn select_draft(harness: &mut Harness<'_, App>) {
    harness
        .root()
        .children_recursive()
        .find(|n| {
            n.accesskit_node().role() == Role::ListBoxOption
                && n.accesskit_node().label().is_some_and(|l| l.starts_with("41: draft, waiting for approval"))
        })
        .expect("the draft's row")
        .click();
    harness.run();
}

#[test]
fn going_live_is_asked_through_the_confirmation_the_page_opens_and_the_window_reports_what_the_owner_decided() {
    let (mut harness, log, server, w) = start();
    connect_n3xu5(&mut harness, &server);
    drafted(&mut harness, &w);
    select_draft(&mut harness);
    click(&mut harness, "Make live");
    // The confirmation says what happens next; the keyboard is on Cancel; nothing has been asked yet.
    harness.get_by_role_and_label(Role::AlertDialog, "Ask to make live");
    harness.get_by_label("Ask n3xu5 to make draft 41 of Chair Co. the live site?");
    harness.get_by_label(
        "WebCraft will ask n3xu5. An owner makes it live on n3xu5.art: WebCraft opens that page in your browser. Nothing changes until they do.",
    );
    assert_eq!(focused_role(&harness), Some((Role::Button, "Cancel".to_owned())));
    assert!(w.lock().expect("lock").golive.is_empty());
    assert!(log.borrow().opened.is_empty());
    click(&mut harness, "Ask n3xu5 to make draft 41 live");

    // n3xu5 was asked; nothing is live; the page was opened (the address is the connected one's), and the window waits.
    assert_eq!(w.lock().expect("lock").golive, [(100, 41)]);
    assert_eq!(log.borrow().opened, [format!("{}/sites/{SITE}/approve/100", server.base)]);
    assert_eq!(status(&harness), "n3xu5 opened a page in your browser. Make it live there.");
    harness.get_by_label_contains("WebCraft looks at the request every few seconds");
    assert!(!status(&harness).contains("is now the live site"));

    // While it is pending, the window keeps looking and says nothing new.
    harness.state_mut().set_decision_every(Duration::ZERO);
    harness.run_steps(6);
    assert_eq!(status(&harness), "n3xu5 opened a page in your browser. Make it live there.");
    assert!(log.borrow().published.contains(&"decision"));

    // The owner approves on n3xu5.art: the window says so in words.
    w.lock().expect("lock").states.insert(100, "approved".into());
    harness.run_steps(8);
    assert_eq!(status(&harness), "Draft 41 is now the live site on n3xu5.");
    assert!(harness.query_by_label_contains("WebCraft looks at the request every few seconds").is_none(), "it stopped looking");
    let looked = log.borrow().published.iter().filter(|k| **k == "decision").count();
    harness.run_steps(8);
    assert_eq!(log.borrow().published.iter().filter(|k| **k == "decision").count(), looked, "no more looks after the answer");
    // Nothing the window did could have made it live: the stand-in's live version is still nothing, and the token is in Authorization only.
    assert_eq!(w.lock().expect("lock").live, None);
    for r in server.seen().iter().filter(|r| r.path().starts_with("/api/")) {
        assert_eq!(r.header("authorization"), Some(format!("Bearer {TOKEN}").as_str()));
        assert!(!r.target.contains(TOKEN));
    }
    assert!(!tree_text(&harness).contains(TOKEN));
}

#[test]
fn a_declined_or_superseded_or_expired_request_is_said_and_nothing_changes() {
    for (state, wanted) in [
        ("declined", "An owner said not yet on n3xu5. Nothing was changed."),
        ("superseded", "A newer request for this site took its place on n3xu5. Nothing was changed by this one."),
        ("expired", "Nobody decided on n3xu5 in time, so the request ended. Ask again when an owner is ready."),
    ] {
        let (mut harness, _log, server, w) = start();
        connect_n3xu5(&mut harness, &server);
        drafted(&mut harness, &w);
        select_draft(&mut harness);
        click(&mut harness, "Make live");
        click(&mut harness, "Ask n3xu5 to make draft 41 live");
        harness.state_mut().set_decision_every(Duration::ZERO);
        w.lock().expect("lock").states.insert(100, state.into());
        harness.run_steps(8);
        assert_eq!(status(&harness), wanted, "{state}");
        assert_eq!(w.lock().expect("lock").live, None);
    }
}

#[test]
fn escape_on_the_question_asks_nothing_and_an_ended_sign_in_is_a_sentence_with_a_way_back() {
    let (mut harness, log, server, w) = start();
    connect_n3xu5(&mut harness, &server);
    drafted(&mut harness, &w);
    select_draft(&mut harness);
    click(&mut harness, "Make live");
    press(&mut harness, Key::Escape);
    harness.run_steps(2);
    assert!(w.lock().expect("lock").golive.is_empty(), "Escape asked nothing");
    assert!(log.borrow().opened.is_empty());

    // The token ends: the next thing is a sentence that names the way back, and the button for it is there.
    let host = harness.state().document().site().host.clone().expect("host");
    log.borrow().keychain.remove(&secrets::handle(&host, secrets::EXPIRES)).expect("remove");
    click(&mut harness, "Refresh versions");
    assert!(status(&harness).contains("Your n3xu5 sign-in has ended. Sign in again from WebCraft's window."), "{}", status(&harness));
    click(&mut harness, "Sign in to n3xu5 again");
    assert!(status(&harness).contains("You are signed in to n3xu5 again."), "{}", status(&harness));
    click(&mut harness, "Refresh versions");
    assert!(!status(&harness).contains("has ended"), "{}", status(&harness));
}

#[test]
fn an_agent_that_asks_hears_waiting_until_the_owner_decides_and_cannot_go_live_itself() {
    let (mut harness, _log, server, w) = start();
    connect_n3xu5(&mut harness, &server);
    drafted(&mut harness, &w);
    // The agent asks: the question opens in the window, labelled as the agent's; nothing is asked of n3xu5.
    let told = harness.state_mut().control("ask_to_publish", &json!({})).expect("asks");
    assert!(told["asked"].as_bool().unwrap_or(false), "{told}");
    harness.run_steps(2);
    assert!(w.lock().expect("lock").golive.is_empty());
    harness.get_by_role_and_label(Role::AlertDialog, "Claude asks: Ask to make live");
    let status_now = harness.state_mut().control("publish_status", &json!({})).expect("status");
    assert_eq!(status_now["asked"], "waiting");
    // The person confirms: n3xu5 is asked, and the agent still hears "waiting": it is not approved until the owner decides.
    click(&mut harness, "Ask n3xu5 to make draft 41 live");
    assert_eq!(w.lock().expect("lock").golive, [(100, 41)]);
    let status_now = harness.state_mut().control("publish_status", &json!({})).expect("status");
    assert_eq!(status_now["asked"], "waiting", "{status_now}");
    assert!(status_now["said"].as_str().unwrap_or_default().contains("waits for an owner"), "{status_now}");
    // The owner approves.
    harness.state_mut().set_decision_every(Duration::ZERO);
    w.lock().expect("lock").states.insert(100, "approved".into());
    harness.run_steps(8);
    let status_now = harness.state_mut().control("publish_status", &json!({})).expect("status");
    assert_eq!(status_now["asked"], "approved", "{status_now}");
    assert!(status_now["outcome"].as_str().unwrap_or_default().contains("live site on n3xu5"), "{status_now}");
}
