//! WC-25d: local accounts in `serve` (`docs/design.md` §21.3), against a real server on a free port. Each test is a browser speaking
//! raw HTTP: it loads a form, carries the sign-in cookie and the form's token back, and reads what comes.

mod common;

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::{Reply, request};
use serde_json::json;
use webcraft_model::file::from_json;
use webcraft_model::{Access, Backend, Element, Provider, ProviderKind, ServedPart, SignUp, Site, Tag};
use webcraft_serve::admin::{self, CodeFor};
use webcraft_serve::{Options, Running, start};

const MEMBERS: &str = include_str!("../../../docs/examples/wc24a/members.webcraft");
const PASSWORD: &str = "correct horse battery staple";

impl Reply {
    /// The body, with the entities the pages write for an apostrophe read back.
    fn page_text(&self) -> String {
        String::from_utf8_lossy(&self.body).replace("&#39;", "'").replace("&#x27;", "'").replace("&apos;", "'")
    }
    /// The value of the cookie `name` this answer sets (not one it clears).
    fn sets(&self, name: &str) -> Option<String> {
        self.all("set-cookie")
            .into_iter()
            .filter(|c| !c.contains("Max-Age=0"))
            .filter_map(|c| c.split(';').next())
            .find_map(|pair| pair.strip_prefix(&format!("{name}=")).map(str::to_owned))
    }
    fn clears(&self, name: &str) -> bool {
        self.all("set-cookie").into_iter().any(|c| c.starts_with(&format!("{name}=;")) && c.contains("Max-Age=0"))
    }
    /// The form's hidden token.
    fn token(&self) -> Option<String> {
        let text = self.page_text();
        let at = text.find("name=\"t\" value=\"")? + "name=\"t\" value=\"".len();
        Some(text[at..].split('"').next()?.to_owned())
    }
    /// The recovery code a page shows.
    fn code(&self) -> Option<String> {
        let text = self.page_text();
        let at = text.find("id=\"recovery-code\" type=\"text\" value=\"")?;
        Some(text[at..].split('"').nth(5)?.to_owned())
    }
}

fn form(pairs: &[(&str, &str)]) -> Vec<u8> {
    let mut s = form_urlencoded::Serializer::new(String::new());
    for (k, v) in pairs {
        s.append_pair(k, v);
    }
    s.finish().into_bytes()
}

struct Server {
    running: Running,
    addr: SocketAddr,
    data: PathBuf,
    log: Arc<Mutex<Vec<String>>>,
}

impl Server {
    fn log(&self) -> String {
        self.log.lock().map(|l| l.join("\n")).unwrap_or_default()
    }
}

fn site(sign_up: SignUp) -> Site {
    let mut site = from_json(MEMBERS).expect("the example opens");
    site.backend.auth = vec![Provider { id: "here".into(), kind: ProviderKind::Local { sign_up }, label: "Sign in here".into() }];
    site
}

async fn launch(name: &str, sign_up: SignUp) -> Server {
    launch_site(name, site(sign_up)).await
}

/// The site with a page of its own for signing in and making an account.
fn site_with_parts(sign_up: SignUp) -> Site {
    let mut site = site(sign_up);
    let part = |part| Element::new(Tag::Served { part }, "Part");
    let mut page = site.pages[0].clone();
    page.slug = "join".into();
    page.title = "Join us".into();
    page.access = Access::Anyone;
    page.body = vec![Element::new(Tag::Main, "Main").with_children(vec![
        Element::new(Tag::Heading(1), "Heading").with_text("Join us"),
        part(ServedPart::SignIn),
        part(ServedPart::SignUp),
    ])];
    site.pages.push(page);
    site
}

async fn launch_site(name: &str, site: Site) -> Server {
    let data = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("local-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    let log = Arc::new(Mutex::new(Vec::new()));
    let sink = log.clone();
    let mut options = Options::new("127.0.0.1:0".parse().expect("an address"), data.clone());
    options.limits.set_posts(0, 0);
    options.log = Arc::new(move |line: &str| {
        if let Ok(mut l) = sink.lock() {
            l.push(line.to_owned());
        }
    });
    let running = start(site, options).await.expect("starts");
    let addr = running.addr();
    Server { running, addr, data, log }
}

/// A browser: its sign-in cookie and, once signed in, its session.
#[derive(Default, Clone)]
struct Browser {
    signin: Option<String>,
    session: Option<String>,
}

impl Browser {
    fn cookies(&self) -> String {
        let mut out = Vec::new();
        if let Some(s) = &self.signin {
            out.push(format!("webcraft-signin={s}"));
        }
        if let Some(s) = &self.session {
            out.push(format!("webcraft-session={s}"));
        }
        out.join("; ")
    }

    /// Loads a form page and keeps its sign-in cookie. Returns the form's token.
    async fn load(&mut self, s: &Server, page: &str) -> String {
        let cookies = self.cookies();
        let r = request(s.addr, "GET", &format!("/_webcraft/auth/local/{page}"), &[("Cookie", &cookies)], b"").await;
        assert_eq!(r.status, 200, "{page}: {}", r.page_text());
        assert!(!r.page_text().contains("<script"), "no script on {page}");
        if let Some(c) = r.sets("webcraft-signin") {
            self.signin = Some(c);
        }
        r.token().expect("a token in the form")
    }

    /// Posts a form as this browser, from this site.
    async fn post(&mut self, s: &Server, page: &str, pairs: &[(&str, &str)]) -> Reply {
        let token = self.load(s, page).await;
        let mut all: Vec<(&str, &str)> = vec![("t", &token)];
        all.extend_from_slice(pairs);
        let cookies = self.cookies();
        let r = request(
            s.addr,
            "POST",
            &format!("/_webcraft/auth/local/{page}"),
            &[("Cookie", &cookies), ("Sec-Fetch-Site", "same-origin"), ("Content-Type", "application/x-www-form-urlencoded")],
            &form(&all),
        )
        .await;
        if let Some(c) = r.sets("webcraft-session") {
            self.session = Some(c);
        }
        r
    }

    async fn me(&self, s: &Server) -> Reply {
        let cookies = self.cookies();
        request(s.addr, "GET", "/api/me", &[("Cookie", &cookies)], b"").await
    }
}

async fn sign_up(s: &Server, b: &mut Browser, name: &str, code: Option<&str>) -> Reply {
    let mut pairs = vec![("name", name), ("password", PASSWORD), ("again", PASSWORD)];
    if let Some(c) = code {
        pairs.push(("code", c));
    }
    b.post(s, "sign-up", &pairs).await
}

#[tokio::test]
async fn an_open_site_makes_an_account_shows_its_code_once_and_signs_in() {
    let s = launch("open", SignUp::Open).await;
    let mut b = Browser::default();
    let made = sign_up(&s, &mut b, "Ada_L", None).await;
    assert_eq!(made.status, 200, "{}", made.page_text());
    let code = made.code().expect("the recovery code is shown");
    assert_eq!(code.len(), 29);
    assert_eq!(made.all("cache-control"), ["no-store"]);
    assert!(made.clears("webcraft-signin"), "the sign-in cookie is spent");
    let me = b.me(&s).await;
    assert_eq!(me.status, 200, "{}", me.page_text());
    assert!(me.json()["person"].as_str().is_some_and(|p| p.len() == 43));

    // The name is lower case and taken now, whatever its case.
    let again = sign_up(&s, &mut Browser::default(), "ADA_L", None).await;
    assert_eq!(again.status, 400);
    assert!(again.page_text().contains("That name is taken"), "{}", again.page_text());

    // Signing in again from another browser.
    let mut other = Browser::default();
    let signed = other.post(&s, "sign-in", &[("name", "ada_l"), ("password", PASSWORD)]).await;
    assert_eq!(signed.status, 303, "{}", signed.page_text());
    assert_eq!(other.me(&s).await.json(), me.json(), "the same person");

    // Nothing typed is in the log.
    let log = s.log();
    for secret in [PASSWORD, &code, "ada_l"] {
        assert!(!log.contains(secret), "the log holds {secret:?}: {log}");
    }
    // Only hashes are kept.
    let pool = sqlx::SqlitePool::connect(&format!("sqlite://{}", s.data.join("site.db").display())).await.expect("opens");
    let (password, recovery): (String, String) =
        sqlx::query_as("SELECT password, recovery FROM _webcraft_local WHERE name = 'ada_l'").fetch_one(&pool).await.expect("a row");
    assert!(password.starts_with("$argon2id$v=19$m=19456,t=2,p=1$"), "{password}");
    assert!(!recovery.contains(&code.replace('-', "")) && recovery.len() == 43);
    pool.close().await;
    s.running.stop().await;
}

#[tokio::test]
async fn a_wrong_password_and_an_unknown_name_get_the_same_answer_and_guessing_slows() {
    let s = launch("guess", SignUp::Open).await;
    sign_up(&s, &mut Browser::default(), "ada", None).await;
    let wrong = Browser::default().post(&s, "sign-in", &[("name", "ada"), ("password", "not the password at all")]).await;
    let nobody = Browser::default().post(&s, "sign-in", &[("name", "nobody"), ("password", "not the password at all")]).await;
    assert_eq!((wrong.status, nobody.status), (401, 401));
    assert!(wrong.page_text().contains("That name and password don't match."));
    let strip = |t: String| t.replace("ada", "").replace("nobody", "");
    assert_eq!(
        strip(wrong.page_text()).lines().filter(|l| l.contains("role=\"alert\"")).collect::<Vec<_>>(),
        strip(nobody.page_text()).lines().filter(|l| l.contains("role=\"alert\"")).collect::<Vec<_>>()
    );
    // Four more failures make five; the sixth try waits, even with the right password, and another name doesn't.
    for _ in 0..4 {
        Browser::default().post(&s, "sign-in", &[("name", "ada"), ("password", "still not it at all")]).await;
    }
    let waiting = Browser::default().post(&s, "sign-in", &[("name", "ada"), ("password", PASSWORD)]).await;
    assert_eq!(waiting.status, 401);
    assert!(waiting.page_text().contains("Wait a little"), "{}", waiting.page_text());
    let fresh = Browser::default().post(&s, "sign-in", &[("name", "nobody"), ("password", PASSWORD)]).await;
    assert!(fresh.page_text().contains("don't match"), "another name isn't slowed: {}", fresh.page_text());
    // After the second, the right password works and clears the count.
    tokio::time::sleep(Duration::from_millis(1100)).await;
    let mut b = Browser::default();
    assert_eq!(b.post(&s, "sign-in", &[("name", "ada"), ("password", PASSWORD)]).await.status, 303);
    s.running.stop().await;
}

#[tokio::test]
async fn a_form_must_come_from_this_site_and_this_browser() {
    let s = launch("forms", SignUp::Open).await;
    let body = form(&[("t", "x"), ("name", "ada"), ("password", PASSWORD), ("again", PASSWORD)]);
    // From another site: refused before anything is read.
    let cross = request(
        s.addr,
        "POST",
        "/_webcraft/auth/local/sign-up",
        &[("Sec-Fetch-Site", "cross-site"), ("Content-Type", "application/x-www-form-urlencoded")],
        &body,
    )
    .await;
    assert_eq!(cross.status, 403);
    // From this site but with no sign-in cookie, or one that doesn't match the token: refused.
    let bare = request(s.addr, "POST", "/_webcraft/auth/local/sign-up", &[("Sec-Fetch-Site", "same-origin")], &body).await;
    assert_eq!(bare.status, 400, "{}", bare.page_text());
    let mut b = Browser::default();
    let token = b.load(&s, "sign-up").await;
    let planted = form(&[("t", &format!("{}x", &token[..42])), ("name", "ada"), ("password", PASSWORD), ("again", PASSWORD)]);
    let cookies = b.cookies();
    let wrong = request(s.addr, "POST", "/_webcraft/auth/local/sign-up", &[("Cookie", &cookies), ("Sec-Fetch-Site", "same-origin")], &planted).await;
    assert_eq!(wrong.status, 400);
    // Nothing was made.
    let pool = sqlx::SqlitePool::connect(&format!("sqlite://{}", s.data.join("site.db").display())).await.expect("opens");
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM _webcraft_local").fetch_one(&pool).await.expect("counts");
    assert_eq!(n, 0);
    pool.close().await;
    s.running.stop().await;
}

#[tokio::test]
async fn a_closed_site_takes_only_a_code_made_for_that_name_once() {
    let s = launch("closed", SignUp::Closed).await;
    let no_code = sign_up(&s, &mut Browser::default(), "ada", None).await;
    assert_eq!(no_code.status, 400);
    let data = s.data.clone();
    let code = tokio::task::spawn_blocking(move || admin::code(&data, Some(SignUp::Closed), &Backend::default(), &[], CodeFor::Name("ada")))
        .await
        .expect("joins")
        .expect("a code is made");
    // `invite` (for anyone) is refused on a closed site, and so is a code for a taken name later.
    let data = s.data.clone();
    let anyone = tokio::task::spawn_blocking(move || admin::code(&data, Some(SignUp::Closed), &Backend::default(), &[], CodeFor::Anyone))
        .await
        .expect("joins");
    assert!(anyone.is_err());
    // Another name can't use it.
    let other = sign_up(&s, &mut Browser::default(), "bob", Some(&code)).await;
    assert_eq!(other.status, 400, "{}", other.page_text());
    // The right name can, with the code typed loosely; and only once.
    let typed = code.to_lowercase().replace('-', " ");
    let mut b = Browser::default();
    let made = sign_up(&s, &mut b, "ada", Some(&typed)).await;
    assert_eq!(made.status, 200, "{}", made.page_text());
    assert_eq!(b.me(&s).await.status, 200);
    let twice = sign_up(&s, &mut Browser::default(), "ada2", Some(&code)).await;
    assert_eq!(twice.status, 400);
    let data = s.data.clone();
    let taken = tokio::task::spawn_blocking(move || admin::code(&data, Some(SignUp::Closed), &Backend::default(), &[], CodeFor::Name("ada")))
        .await
        .expect("joins");
    assert!(taken.is_err(), "a name that has an account gets no code");
    assert!(!s.log().contains(&code));
    s.running.stop().await;
}

#[tokio::test]
async fn an_invite_works_once_for_any_name() {
    let s = launch("invite", SignUp::Invite).await;
    let data = s.data.clone();
    let code = tokio::task::spawn_blocking(move || admin::code(&data, Some(SignUp::Invite), &Backend::default(), &[], CodeFor::Anyone))
        .await
        .expect("joins")
        .expect("a code");
    assert_eq!(sign_up(&s, &mut Browser::default(), "carol", Some(&code)).await.status, 200);
    assert_eq!(sign_up(&s, &mut Browser::default(), "dave", Some(&code)).await.status, 400, "used once");
    s.running.stop().await;
}

#[tokio::test]
async fn recovery_sets_a_new_password_ends_every_session_and_gives_a_new_code() {
    let s = launch("recover", SignUp::Open).await;
    let mut first = Browser::default();
    let code = sign_up(&s, &mut first, "ada", None).await.code().expect("a code");
    assert_eq!(first.me(&s).await.status, 200);
    let new_password = "a whole new password here";
    let wrong = Browser::default()
        .post(&s, "recover", &[("name", "ada"), ("code", "0000-0000-0000-0000-0000-0000"), ("password", new_password), ("again", new_password)])
        .await;
    assert_eq!(wrong.status, 401);
    assert!(wrong.page_text().contains("That name and code don't match."));
    let mut b = Browser::default();
    let done = b.post(&s, "recover", &[("name", "ada"), ("code", &code), ("password", new_password), ("again", new_password)]).await;
    assert_eq!(done.status, 200, "{}", done.page_text());
    let new_code = done.code().expect("a new code");
    assert_ne!(new_code, code);
    assert_eq!(b.me(&s).await.status, 200, "signed in now");
    assert_eq!(first.me(&s).await.status, 401, "the other session ended");
    assert_eq!(Browser::default().post(&s, "sign-in", &[("name", "ada"), ("password", PASSWORD)]).await.status, 401, "the old password is gone");
    assert_eq!(Browser::default().post(&s, "sign-in", &[("name", "ada"), ("password", new_password)]).await.status, 303);
    let again = Browser::default().post(&s, "recover", &[("name", "ada"), ("code", &code), ("password", PASSWORD), ("again", PASSWORD)]).await;
    assert_eq!(again.status, 401, "the old code is used up");
    s.running.stop().await;
}

#[tokio::test]
async fn changing_the_password_needs_the_current_one_and_ends_every_other_session() {
    let s = launch("change", SignUp::Open).await;
    let mut here = Browser::default();
    sign_up(&s, &mut here, "ada", None).await;
    let mut there = Browser::default();
    assert_eq!(there.post(&s, "sign-in", &[("name", "ada"), ("password", PASSWORD)]).await.status, 303);
    let new_password = "another long password";
    let wrong = here.post(&s, "password", &[("current", "not my password"), ("password", new_password), ("again", new_password)]).await;
    assert_eq!(wrong.status, 401);
    let done = here.post(&s, "password", &[("current", PASSWORD), ("password", new_password), ("again", new_password)]).await;
    assert_eq!(done.status, 200, "{}", done.page_text());
    assert_eq!(here.me(&s).await.status, 200, "this session stays");
    assert_eq!(there.me(&s).await.status, 401, "the other one ended");
    // Signed out, the page sends you to sign in.
    let out = request(s.addr, "GET", "/_webcraft/auth/local/password", &[], b"").await;
    assert_eq!(out.status, 303);
    s.running.stop().await;
}

#[tokio::test]
async fn the_sign_in_page_lists_the_local_form_and_status_counts_it() {
    let s = launch("page", SignUp::Open).await;
    let page = request(s.addr, "GET", "/_webcraft/auth/sign-in?next=/members.html", &[], b"").await;
    assert_eq!(page.status, 200);
    assert!(page.page_text().contains("/_webcraft/auth/local/sign-in?next=%2Fmembers.html"), "{}", page.page_text());
    // A short password and two that differ are refused with words.
    let short = Browser::default().post(&s, "sign-up", &[("name", "ada"), ("password", "short"), ("again", "short")]).await;
    assert!(short.page_text().contains("at least 12"), "{}", short.page_text());
    let differ = Browser::default().post(&s, "sign-up", &[("name", "ada"), ("password", PASSWORD), ("again", "something else entirely")]).await;
    assert!(differ.page_text().contains("aren't the same"));
    let _ = json!({});
    s.running.stop().await;
}

/// Margins and fields of a size to press come from one sheet, a file since the onion profile's policy takes no inline style.
#[tokio::test]
async fn every_page_the_server_writes_itself_links_the_sheet_it_serves() {
    let s = launch("own-pages", SignUp::Open).await;
    for path in
        ["/_webcraft/auth/sign-in", "/_webcraft/auth/local/sign-in", "/_webcraft/auth/local/sign-up", "/_webcraft/auth/local/recover", "/nothing"]
    {
        let page = request(s.addr, "GET", path, &[], b"").await.page_text();
        assert!(page.contains("<link rel=\"stylesheet\" href=\"/_webcraft/pages.css\">"), "{path}: {page}");
        assert!(!page.contains("<style") && !page.contains(" style="), "{path}: {page}");
    }
    let sheet = request(s.addr, "GET", "/_webcraft/pages.css", &[], b"").await;
    assert_eq!((sheet.status, sheet.header("content-type")), (200, Some("text/css; charset=utf-8")));
    assert!(sheet.text().contains("min-height: 44px"), "{}", sheet.text());
    assert_eq!(request(s.addr, "POST", "/_webcraft/pages.css", &[], b"").await.status, 404);
    s.running.stop().await;
}

async fn roles_of(s: &Server, name: &str) -> Vec<String> {
    let pool = sqlx::SqlitePool::connect(&format!("sqlite://{}", s.data.join("site.db").display())).await.expect("opens");
    let text: String = sqlx::query_scalar("SELECT p.roles FROM _webcraft_people p JOIN _webcraft_local l ON l.person = p.id WHERE l.name = ?1")
        .bind(name)
        .fetch_one(&pool)
        .await
        .expect("the person");
    pool.close().await;
    serde_json::from_str(&text).expect("a list")
}

#[tokio::test]
async fn a_code_made_with_a_role_gives_it_at_sign_up_and_a_role_the_site_lacks_is_refused() {
    let s = launch("code-role", SignUp::Closed).await;
    let site_roles = Backend { roles: vec!["editor".to_owned()], ..Backend::default() };
    // A role the site doesn't declare is refused when the code is made, and no code is kept.
    let (data, roles) = (s.data.clone(), site_roles.clone());
    let bad = tokio::task::spawn_blocking(move || admin::code(&data, Some(SignUp::Closed), &roles, &["admin".to_owned()], CodeFor::Name("wren")))
        .await
        .expect("joins");
    assert!(bad.is_err_and(|e| e.to_string().contains("the site's roles are editor")));
    // Roles go with a code for one name.
    let (data, roles) = (s.data.clone(), site_roles.clone());
    let anyone = tokio::task::spawn_blocking(move || admin::code(&data, Some(SignUp::Invite), &roles, &["editor".to_owned()], CodeFor::Anyone))
        .await
        .expect("joins");
    assert!(anyone.is_err());
    // A code with a role: the account has it from sign-up, and the next account made with a plain code has none.
    let (data, roles) = (s.data.clone(), site_roles.clone());
    let with = tokio::task::spawn_blocking(move || admin::code(&data, Some(SignUp::Closed), &roles, &["editor".to_owned()], CodeFor::Name("wren")))
        .await
        .expect("joins")
        .expect("a code");
    let (data, roles) = (s.data.clone(), site_roles);
    let plain = tokio::task::spawn_blocking(move || admin::code(&data, Some(SignUp::Closed), &roles, &[], CodeFor::Name("ada")))
        .await
        .expect("joins")
        .expect("a code");
    assert_eq!(sign_up(&s, &mut Browser::default(), "wren", Some(&with)).await.status, 200);
    assert_eq!(sign_up(&s, &mut Browser::default(), "ada", Some(&plain)).await.status, 200);
    assert_eq!(roles_of(&s, "wren").await, vec!["editor".to_owned()]);
    assert!(roles_of(&s, "ada").await.is_empty());
    s.running.stop().await;
}

#[tokio::test]
async fn an_invites_table_from_before_roles_gets_its_column() {
    let data = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("local-old-invites-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    std::fs::create_dir_all(&data).expect("a folder");
    let url = format!("sqlite://{}?mode=rwc", data.join("site.db").display());
    let pool = sqlx::SqlitePool::connect(&url).await.expect("opens");
    sqlx::query("CREATE TABLE _webcraft_invites (hash TEXT PRIMARY KEY NOT NULL, name TEXT, expires INTEGER NOT NULL)")
        .execute(&pool)
        .await
        .expect("old table");
    sqlx::query("INSERT INTO _webcraft_invites (hash, name, expires) VALUES ('old', NULL, 9999999999)").execute(&pool).await.expect("old row");
    pool.close().await;
    let d = data.clone();
    tokio::task::spawn_blocking(move || {
        admin::code(
            &d,
            Some(SignUp::Closed),
            &Backend { roles: vec!["editor".to_owned()], ..Backend::default() },
            &["editor".to_owned()],
            CodeFor::Name("wren"),
        )
    })
    .await
    .expect("joins")
    .expect("a code");
    let pool = sqlx::SqlitePool::connect(&url).await.expect("opens");
    let rows: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM _webcraft_invites").fetch_one(&pool).await.expect("counts");
    let with: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM _webcraft_invites WHERE roles IS NOT NULL").fetch_one(&pool).await.expect("counts");
    assert_eq!((rows, with), (2, 1), "the old row stays, with no roles");
    pool.close().await;
}

/// A code the operator makes, for `name` or for anyone.
async fn code_for(s: &Server, kind: SignUp, name: Option<&'static str>) -> String {
    let data = s.data.clone();
    let made = move || admin::code(&data, Some(kind), &Backend::default(), &[], name.map_or(CodeFor::Anyone, CodeFor::Name));
    tokio::task::spawn_blocking(made).await.expect("runs").expect("a code")
}

/// The page of the site with the parts, as this browser gets it.
async fn join(s: &Server, b: &mut Browser, query: &str) -> Reply {
    let r = request(s.addr, "GET", &format!("/join.html{query}"), &[("Cookie", &b.cookies())], b"").await;
    b.signin = r.sets("webcraft-signin").or(b.signin.take());
    r
}

/// Posts a form of a part as a browser that has its token `t`.
async fn send(s: &Server, b: &mut Browser, part: &str, pairs: &[(&str, &str)]) -> Reply {
    let headers = [("Cookie", &*b.cookies()), ("Sec-Fetch-Site", "same-origin"), ("Content-Type", "application/x-www-form-urlencoded")];
    let r = request(s.addr, "POST", &format!("/_webcraft/auth/local/{part}"), &headers, &form(pairs)).await;
    b.signin = r.sets("webcraft-signin").or(b.signin.take());
    b.session = r.sets("webcraft-session").or(b.session.take());
    r
}

#[tokio::test]
async fn a_page_with_the_parts_is_where_people_sign_in_and_come_back_to() {
    let s = launch_site("parts", site_with_parts(SignUp::Open)).await;
    sign_up(&s, &mut Browser::default(), "ada", None).await;
    // Someone who may not see a page is sent to the site's own, and so is whoever follows an old link.
    for path in ["/members.html", "/_webcraft/auth/sign-in?next=/members.html"] {
        let r = request(s.addr, "GET", path, &[], b"").await;
        assert_eq!((r.status, r.all("location")), (303, vec!["/join.html?next=%2Fmembers.html"]), "{path}");
    }
    let mut b = Browser::default();
    let page = join(&s, &mut b, "?next=%2Fmembers.html").await;
    let html = page.page_text();
    assert_eq!((page.status, page.all("cache-control")), (200, vec!["no-store"]), "{html}");
    assert!(html.contains("id=\"sign-in-name\"") && html.contains("id=\"sign-up-again\""), "both parts are drawn: {html}");
    assert!(!html.contains("<script"), "{html}");
    let token = b.signin.clone().expect("the page keeps a cookie for its forms");
    assert_eq!(html.matches(&format!("name=\"t\" value=\"{token}\"")).count(), 2, "both forms carry the cookie's token: {html}");

    // A wrong password comes back to the same page, with the name and without the password.
    let typed = "\"><script>x</script>";
    for name in ["ada", typed] {
        let tried = [("t", &*token), ("next", "/members.html"), ("page", "join"), ("name", name), ("password", "not it, not at all")];
        let wrong = send(&s, &mut b, "sign-in", &tried).await;
        let html = wrong.page_text();
        assert_eq!(wrong.status, 401, "{html}");
        assert!(html.contains("<h1>Join us</h1>") && html.contains("<title>Error: Join us</title>"), "{html}");
        assert!(html.contains("That name and password don't match."), "{html}");
        assert!(!html.contains("not it, not at all") && !html.contains("<script"), "{html}");
        assert!(html.contains("id=\"sign-up-name\""), "the other part is still there: {html}");
        assert_eq!(wrong.all("set-cookie").len(), 1, "one cookie for both forms");
        assert_eq!(html.matches(&format!("name=\"t\" value=\"{token}\"")).count(), 2, "{html}");
        assert!(name != "ada" || html.contains("value=\"ada\""), "{html}");
    }
    let right =
        send(&s, &mut b, "sign-in", &[("t", &token), ("next", "/members.html"), ("page", "join"), ("name", "ada"), ("password", PASSWORD)]).await;
    assert_eq!((right.status, right.all("location")), (303, vec!["/members.html"]), "{}", right.page_text());
    // Whoever is signed in is told so, and offered the way out.
    let html = join(&s, &mut b, "").await.page_text();
    assert!(html.contains("You are signed in as ada.") && html.contains("action=\"/_webcraft/auth/sign-out\""), "{html}");
    assert!(!html.contains("id=\"sign-in-name\""), "{html}");
    s.running.stop().await;
}

#[tokio::test]
async fn an_account_made_on_the_site_s_page_shows_its_code_there_and_every_mistake_at_once() {
    let s = launch_site("parts-up", site_with_parts(SignUp::Invite)).await;
    let mut b = Browser::default();
    join(&s, &mut b, "").await;
    let token = b.signin.clone().expect("a cookie");
    let bad = [("t", &*token), ("page", "join"), ("name", "a b"), ("password", "short"), ("again", "short"), ("code", "nope-<b>")];
    let wrong = send(&s, &mut b, "sign-up", &bad).await;
    let html = wrong.page_text();
    assert_eq!(wrong.status, 400);
    for (field, says) in [("name", "A name is 3 to 32"), ("password", "at least 12 characters"), ("code", "That code isn't one")] {
        let line = html.lines().find(|l| l.contains(&format!("id=\"sign-up-{field}-error\""))).unwrap_or_default();
        assert!(line.contains(says), "{field}: {line}");
    }
    assert!(html.contains("value=\"a b\"") && html.contains("value=\"nope-&lt;b&gt;\""), "the name and the code are kept: {html}");
    assert!(!html.contains("short"), "a password never comes back: {html}");
    assert_eq!(html.matches(" autofocus").count(), 1, "{html}");

    let code = code_for(&s, SignUp::Invite, None).await;
    let made = [("t", &*token), ("page", "join"), ("name", "grace"), ("password", PASSWORD), ("again", PASSWORD), ("code", &code)];
    let made = send(&s, &mut b, "sign-up", &made).await;
    let html = made.page_text();
    assert_eq!(made.status, 200, "{html}");
    assert!(html.contains("<h1>Join us</h1>") && made.code().is_some_and(|c| c.len() == 29), "{html}");
    assert!(!html.contains("id=\"sign-in-name\"") && !html.contains(PASSWORD), "only the code is left to see: {html}");
    assert!(made.clears("webcraft-signin"));
    assert_eq!(b.me(&s).await.status, 200, "and the person is signed in");
    s.running.stop().await;
}

#[tokio::test]
async fn a_form_comes_back_to_no_page_but_one_with_the_part() {
    let mut site = site_with_parts(SignUp::Open);
    site.pages.iter_mut().for_each(|p| p.title = format!("The page {}", p.slug));
    let s = launch_site("parts-page", site).await;
    let mut b = Browser::default();
    join(&s, &mut b, "").await;
    let token = b.signin.clone().expect("a cookie");
    for page in ["", "members", "index", "nowhere", "../join", "/etc/passwd", "https://elsewhere.example", "\"><script>x</script>"] {
        let r = send(&s, &mut b, "sign-in", &[("t", &token), ("page", page), ("name", "ada"), ("password", "x")]).await;
        let html = r.page_text();
        assert_eq!(r.status, 401, "{page}");
        assert!(html.contains("<title>Error: Sign in</title>") && !html.contains("The page") && !html.contains("<script"), "{page}: {html}");
    }
    s.running.stop().await;
}

#[tokio::test]
async fn a_form_open_too_long_comes_back_with_what_was_typed_and_can_be_sent_again() {
    let s = launch_site("parts-late", site_with_parts(SignUp::Open)).await;
    // The cookie is gone after its ten minutes, and the form still has the old token.
    let mut b = Browser::default();
    let sent = [("t", "an-old-token"), ("page", "join"), ("name", "ada"), ("password", PASSWORD), ("again", PASSWORD)];
    let late = send(&s, &mut b, "sign-up", &sent).await;
    let html = late.page_text();
    assert_eq!(late.status, 400, "{html}");
    assert!(html.contains("This form was open for a long time") && html.contains("value=\"ada\"") && !html.contains(PASSWORD), "{html}");
    let token = b.signin.clone().expect("a new cookie");
    let sent = [("t", &*token), ("page", "join"), ("name", "ada"), ("password", PASSWORD), ("again", PASSWORD)];
    assert_eq!(send(&s, &mut b, "sign-up", &sent).await.status, 200, "sent again, it is done");
    s.running.stop().await;
}

#[tokio::test]
async fn a_name_is_not_said_to_be_taken_to_someone_with_no_code() {
    for (name, kind) in [("names-closed", SignUp::Closed), ("names-invite", SignUp::Invite)] {
        let s = launch(name, kind).await;
        let code = code_for(&s, kind, (kind == SignUp::Closed).then_some("ada")).await;
        assert_eq!(sign_up(&s, &mut Browser::default(), "ada", Some(&code)).await.status, 200);
        let guess = "0000-0000-0000-0000-0000-0000";
        let errors = |r: Reply| r.page_text().lines().filter(|l| l.contains("-error\">")).map(str::to_owned).collect::<Vec<_>>();
        let taken = errors(sign_up(&s, &mut Browser::default(), "ada", Some(guess)).await);
        let free = errors(sign_up(&s, &mut Browser::default(), "bea", Some(guess)).await);
        assert_eq!(taken, free);
        assert!(!taken.is_empty());
        // Someone with a code is told, and the code isn't spent.
        if kind == SignUp::Invite {
            let code = code_for(&s, SignUp::Invite, None).await;
            let r = sign_up(&s, &mut Browser::default(), "ada", Some(&code)).await;
            assert!(r.page_text().contains("That name is taken"), "{}", r.page_text());
            assert_eq!(sign_up(&s, &mut Browser::default(), "bea", Some(&code)).await.status, 200);
        }
        s.running.stop().await;
    }
}

#[tokio::test]
async fn guesses_sent_at_once_are_counted_and_never_keep_a_recovery_code_out() {
    let s = Arc::new(launch("guess-at-once", SignUp::Open).await);
    let code = sign_up(&s, &mut Browser::default(), "ada", None).await.code().expect("a code");
    let mut b = Browser::default();
    let token = b.load(&s, "sign-in").await;
    let tries: Vec<_> = (0..20)
        .map(|n| {
            let (s, mut b, token) = (s.clone(), b.clone(), token.clone());
            tokio::spawn(
                async move { send(&s, &mut b, "sign-in", &[("t", &token), ("name", "ada"), ("password", &format!("guess number {n}"))]).await },
            )
        })
        .collect();
    let mut looked_at = 0;
    for tried in tries {
        looked_at += usize::from(tried.await.expect("answers").page_text().contains("don't match"));
    }
    // The first wait is one second, so a slow machine may let one or two more through.
    assert!((5..=7).contains(&looked_at), "{looked_at} of 20 passwords were looked at");
    // Whoever keeps guessing can make the owner's password wait, but not the recovery code.
    for _ in 0..3 {
        send(&s, &mut b, "sign-in", &[("t", &token), ("name", "ada"), ("password", "once more")]).await;
    }
    let new = "a whole new password here";
    let back = Browser::default().post(&s, "recover", &[("name", "ada"), ("code", &code), ("password", new), ("again", new)]).await;
    assert_eq!(back.status, 200, "{}", back.page_text());
    assert_eq!(Browser::default().post(&s, "sign-in", &[("name", "ada"), ("password", new)]).await.status, 303, "and the count starts again");
    Arc::into_inner(s).expect("every try is over").running.stop().await;
}

#[tokio::test]
async fn one_recovery_code_works_once_even_when_two_people_send_it_at_once() {
    let s = launch("recover-race", SignUp::Open).await;
    let code = sign_up(&s, &mut Browser::default(), "ada", None).await.code().expect("a code");
    let (first, second) = ("the first new password", "the second new password");
    let (mut a, mut b) = (Browser::default(), Browser::default());
    let pairs = |new| [("name", "ada"), ("code", &*code), ("password", new), ("again", new)];
    let (one, two) = (pairs(first), pairs(second));
    let (ra, rb) = tokio::join!(a.post(&s, "recover", &one), b.post(&s, "recover", &two));
    let mut said = [ra.status, rb.status];
    said.sort_unstable();
    assert_eq!(said, [200, 401]);
    let (won, code, password) = if ra.status == 200 { (&a, ra.code(), first) } else { (&b, rb.code(), second) };
    assert_eq!(won.me(&s).await.status, 200);
    assert_eq!(Browser::default().post(&s, "sign-in", &[("name", "ada"), ("password", password)]).await.status, 303);
    let new = "yet another password";
    let pairs = [("name", "ada"), ("code", &*code.expect("a code")), ("password", new), ("again", new)];
    assert_eq!(Browser::default().post(&s, "recover", &pairs).await.status, 200, "the code that was shown is the one that works");
    s.running.stop().await;
}

/// Sends the same form three times: twice at once, and once more when both are answered. Every answer must show one code, and it must work.
async fn thrice(s: &Server, b: &mut Browser, part: &str, pairs: &[(&str, &str)]) {
    let (mut one, mut two) = (b.clone(), b.clone());
    let (first, second) = tokio::join!(send(s, &mut one, part, pairs), send(s, &mut two, part, pairs));
    let third = send(s, b, part, pairs).await;
    let codes: Vec<_> = [&first, &second, &third].map(|r| (r.status, r.code().expect("a code"))).into();
    assert!(codes.iter().all(|c| *c == (200, codes[0].1.clone())), "{codes:?}");
    assert_eq!(b.me(s).await.status, 200);
    // Another password in the same form, or the same form from a browser with another token, gets no code.
    let mut other = pairs.to_vec();
    other.iter_mut().filter(|(k, _)| matches!(*k, "password" | "again")).for_each(|(_, v)| *v = "not that password");
    let r = send(s, &mut one, part, &other).await;
    assert!(r.code().is_none() && r.status >= 400, "{}", r.page_text());
    let mut stranger = Browser::default();
    let plain: Vec<_> = pairs.iter().filter(|(k, _)| *k != "t" && *k != "page").copied().collect();
    let r = stranger.post(s, part, &plain).await;
    assert!(r.code().is_none() && r.status >= 400, "{}", r.page_text());
    let new = "a whole new password here";
    let r = stranger.post(s, "recover", &[("name", "ada"), ("code", &codes[0].1), ("password", new), ("again", new)]).await;
    assert_eq!(r.status, 200, "the code that was shown works: {}", r.page_text());
}

#[tokio::test]
async fn a_button_pressed_twice_shows_the_code_that_was_kept() {
    for (name, kind) in [("twice-open", SignUp::Open), ("twice-invite", SignUp::Invite)] {
        let s = launch_site(name, site_with_parts(kind)).await;
        let invite = if kind == SignUp::Invite { code_for(&s, kind, None).await } else { String::new() };
        let mut b = Browser::default();
        join(&s, &mut b, "").await;
        let token = b.signin.clone().expect("a cookie");
        let pairs = [("t", &*token), ("page", "join"), ("name", "ada"), ("password", PASSWORD), ("again", PASSWORD), ("code", &*invite)];
        thrice(&s, &mut b, "sign-up", &pairs).await;
        s.running.stop().await;
    }
    let s = launch("twice-recover", SignUp::Open).await;
    let code = sign_up(&s, &mut Browser::default(), "ada", None).await.code().expect("a code");
    let mut b = Browser::default();
    let token = b.load(&s, "recover").await;
    let new = "another good password";
    thrice(&s, &mut b, "recover", &[("t", &token), ("name", "ada"), ("code", &code), ("password", new), ("again", new)]).await;
    s.running.stop().await;
}

#[tokio::test]
async fn a_sign_in_with_the_old_password_never_outlives_a_recovery() {
    let s = Arc::new(launch("behind", SignUp::Open).await);
    let mut code = sign_up(&s, &mut Browser::default(), "ada", None).await.code().expect("a code");
    let mut old = PASSWORD.to_owned();
    for round in 0..4 {
        let mut thief = Browser::default();
        let token = thief.load(&s, "sign-in").await;
        let tries: Vec<_> = (0..4)
            .map(|n| {
                let (s, mut b, token, old) = (s.clone(), thief.clone(), token.clone(), old.clone());
                tokio::spawn(async move {
                    // They start while the recovery hashes, so that they end just behind it.
                    tokio::time::sleep(Duration::from_millis(10 + 15 * n)).await;
                    send(&s, &mut b, "sign-in", &[("t", &token), ("name", "ada"), ("password", &old)]).await;
                    b
                })
            })
            .collect();
        let new = format!("the good password {round}");
        let back = Browser::default().post(&s, "recover", &[("name", "ada"), ("code", &code), ("password", &new), ("again", &new)]).await;
        code = back.code().unwrap_or_else(|| panic!("a code: {}", back.page_text()));
        for tried in tries {
            let b = tried.await.expect("answers");
            assert!(b.session.is_none() || b.me(&s).await.status == 401, "round {round}: a session outlived the change");
        }
        old = new;
    }
    Arc::into_inner(s).expect("every try is over").running.stop().await;
}

#[tokio::test]
async fn signing_in_again_ends_the_session_that_the_browser_had() {
    let s = launch_site("again", site_with_parts(SignUp::Open)).await;
    let mut b = Browser::default();
    sign_up(&s, &mut b, "ada", None).await;
    let before = b.clone();
    assert_eq!(before.me(&s).await.status, 200);
    let html = join(&s, &mut b, "").await.page_text();
    assert_eq!(html.matches("You are signed in as ada.").count(), 2, "neither part offers what is done: {html}");
    assert_eq!(b.post(&s, "sign-in", &[("name", "ada"), ("password", PASSWORD)]).await.status, 303);
    assert_eq!((before.me(&s).await.status, b.me(&s).await.status), (401, 200));
    s.running.stop().await;
}

#[tokio::test]
async fn a_part_that_is_a_question_for_the_client_is_no_place_to_sign_in() {
    let mut site = site_with_parts(SignUp::Open);
    let page = site.pages.iter_mut().find(|p| p.slug == "join").expect("the page");
    page.body[0].children[1].review = Some(webcraft_model::ReviewMark::Ask { id: "q1".into(), question: "Members?".into() });
    let s = launch_site("asked", site).await;
    let r = request(s.addr, "GET", "/members.html", &[], b"").await;
    let to = r.all("location");
    assert!(r.status == 303 && to[0].starts_with("/_webcraft/auth/"), "{to:?}");
    let plain = request(s.addr, "GET", to[0], &[], b"").await;
    assert_eq!(plain.status, 200, "{}", plain.page_text());
    s.running.stop().await;
}

#[tokio::test]
async fn a_page_with_a_part_is_kept_by_nobody_however_it_is_asked_for() {
    let s = launch_site("nobody-keeps", site_with_parts(SignUp::Open)).await;
    let get = request(s.addr, "GET", "/join.html", &[], b"").await;
    let head = request(s.addr, "HEAD", "/join.html", &[], b"").await;
    let since = request(s.addr, "GET", "/join.html", &[("If-None-Match", "*"), ("If-Modified-Since", "Fri, 01 Jan 2100 00:00:00 GMT")], b"").await;
    for r in [get, head, since] {
        assert_eq!((r.status, r.all("cache-control"), r.all("etag")), (200, vec!["no-store"], vec![]));
    }
    s.running.stop().await;
}

/// The site with a page for people who are signed in, that has the parts about their account.
fn site_with_account_page(access: Access) -> Site {
    let mut site = site_with_parts(SignUp::Open);
    let mut page = site.pages.last().expect("a page").clone();
    page.slug = "account".into();
    page.title = "Your account".into();
    page.access = access;
    let part = |part| Element::new(Tag::Served { part }, "Part");
    page.body = vec![Element::new(Tag::Main, "Main").with_children(vec![part(ServedPart::Password), part(ServedPart::RecoveryCode)])];
    site.pages.push(page);
    site
}

#[tokio::test]
async fn a_new_recovery_code_needs_the_password_and_ends_the_old_code() {
    let s = launch_site("new-code", site_with_account_page(Access::SignedIn)).await;
    let mut b = Browser::default();
    let first = sign_up(&s, &mut b, "ada", None).await.code().expect("a code");
    let page = request(s.addr, "GET", "/account.html", &[("Cookie", &b.cookies())], b"").await;
    b.signin = page.sets("webcraft-signin");
    let token = b.signin.clone().expect("a cookie");
    let html = page.page_text();
    assert!(html.contains("id=\"password-current\"") && html.contains("id=\"recovery-code-current\""), "{html}");
    let ask = |password| [("t", &*token), ("page", "account"), ("current", password)];
    let wrong = send(&s, &mut b, "recovery-code", &ask("not that password")).await;
    let html = wrong.page_text();
    assert!(wrong.status == 401 && html.contains("That isn't your password now.") && wrong.code().is_none(), "{html}");
    assert!(html.contains("<title>Error: Your account</title>") && html.contains("id=\"password-current\""), "on its own page: {html}");

    // Pressed twice: one code, and it is the one that works.
    let (mut one, mut two) = (b.clone(), b.clone());
    let pairs = ask(PASSWORD);
    let (ra, rb) = tokio::join!(send(&s, &mut one, "recovery-code", &pairs), send(&s, &mut two, "recovery-code", &pairs));
    let codes = [ra, rb].map(|r| {
        assert!(r.status == 200 && r.clears("webcraft-signin"), "{}", r.page_text());
        r.code().expect("a code")
    });
    assert!(codes[0] == codes[1] && codes[0] != first, "{codes:?} {first}");
    let last = b.post(&s, "recovery-code", &[("current", PASSWORD)]).await.code();
    // The cookie ended with the answer, so the next form has another token, and another code. (After a minute the same token gives another too:
    // `code_now`'s own test.)
    b.signin = None;
    let newest = b.post(&s, "recovery-code", &[("current", PASSWORD)]).await.code().expect("a code");
    assert_ne!(Some(&newest), last.as_ref());
    let new = "a whole new password here";
    let back = |code: String| {
        let s = &s;
        async move { Browser::default().post(s, "recover", &[("name", "ada"), ("code", &code), ("password", new), ("again", new)]).await.status }
    };
    assert_eq!((back(first).await, back(codes[0].clone()).await, back(newest).await), (401, 401, 200));
    s.running.stop().await;
}

#[tokio::test]
async fn whoever_is_not_signed_in_is_shown_the_way_and_no_form() {
    let s = launch_site("account-anyone", site_with_account_page(Access::Anyone)).await;
    let mut b = Browser::default();
    let html = request(s.addr, "GET", "/account.html", &[], b"").await.page_text();
    assert!(!html.contains("type=\"password\"") && !html.contains("type='password'"), "{html}");
    assert_eq!(html.matches("href=\"/join.html?next=%2Faccount.html\"").count(), 2, "{html}");
    // The plain addresses lead to sign in, and then to the site's own page for it.
    for part in ["password", "recovery-code"] {
        let r = request(s.addr, "GET", &format!("/_webcraft/auth/local/{part}"), &[], b"").await;
        assert_eq!((r.status, r.all("location")), (303, vec!["/join.html?next=%2Faccount.html%3Fnext%3D%252F"]), "{part}");
        join(&s, &mut b, "").await;
        let token = b.signin.clone().expect("a cookie");
        let sent = [("t", &*token), ("page", "account"), ("current", PASSWORD), ("password", "another password"), ("again", "another password")];
        let r = send(&s, &mut b, part, &sent).await;
        assert!(r.status == 303 && r.code().is_none(), "{part}: {}", r.page_text());
    }
    // Signed in, the sign-in part leads there.
    sign_up(&s, &mut b, "ada", None).await;
    let html = join(&s, &mut b, "").await.page_text();
    assert!(html.contains(">Change your password</a>") && html.contains("href=\"/account.html?next=%2F\""), "{html}");
    s.running.stop().await;
}

#[tokio::test]
async fn guessing_the_password_in_an_open_session_is_slowed_too() {
    let s = launch("open-session", SignUp::Open).await;
    let mut b = Browser::default();
    sign_up(&s, &mut b, "ada", None).await;
    let mut said = Vec::new();
    for n in 0..7 {
        let part = if n % 2 == 0 { "recovery-code" } else { "password" };
        let guess = format!("guess number {n}");
        let r = b.post(&s, part, &[("current", &guess), ("password", "another password"), ("again", "another password")]).await;
        said.push(r.page_text().contains("Too many wrong tries"));
    }
    assert!(said[..5].iter().all(|w| !w) && said[5..].iter().any(|w| *w), "{said:?}");
    s.running.stop().await;
}

#[tokio::test]
async fn a_new_password_ends_the_code_that_whoever_knew_the_old_one_made() {
    let s = launch_site("thief-code", site_with_account_page(Access::SignedIn)).await;
    let mut owner = Browser::default();
    sign_up(&s, &mut owner, "ada", None).await;
    let mut thief = Browser::default();
    thief.post(&s, "sign-in", &[("name", "ada"), ("password", PASSWORD)]).await;
    let stolen = thief.post(&s, "recovery-code", &[("current", PASSWORD)]).await.code().expect("a code");

    owner.signin = request(s.addr, "GET", "/account.html", &[("Cookie", &owner.cookies())], b"").await.sets("webcraft-signin");
    let token = owner.signin.clone().expect("a cookie");
    let new = "the owner's new password";
    let sent = [("t", &*token), ("page", "account"), ("current", PASSWORD), ("password", new), ("again", new)];
    // Everything that is wrong at once.
    let bad = [("t", &*token), ("page", "account"), ("current", "not that one"), ("password", "short"), ("again", "short")];
    let html = send(&s, &mut owner, "password", &bad).await.page_text();
    assert!(html.contains("id=\"password-current-error\"") && html.contains("id=\"password-password-error\""), "{html}");
    let (mut one, mut two) = (owner.clone(), owner.clone());
    let (ra, rb) = tokio::join!(send(&s, &mut one, "password", &sent), send(&s, &mut two, "password", &sent));
    for r in [&ra, &rb] {
        let html = r.page_text();
        assert_eq!(r.status, 200, "{html}");
        assert!(
            html.contains("<title>Your password is changed: Your account</title>") && html.contains("<p>Your password is changed.</p>"),
            "{html}"
        );
        assert!(html.contains("The recovery code of ada"), "{html}");
    }
    let (code, again) = (ra.code().expect("a code"), rb.code());
    assert_eq!(Some(&code), again.as_ref(), "pressed twice, one code");
    assert_eq!(thief.me(&s).await.status, 401);
    let back = |code: String| {
        let s = &s;
        async move { Browser::default().post(s, "recover", &[("name", "ada"), ("code", &code), ("password", new), ("again", new)]).await.status }
    };
    assert_eq!((back(stolen).await, back(code).await), (401, 200));
    s.running.stop().await;
}

/// The site with a page that lists where a person is signed in.
fn site_with_sessions() -> Site {
    let mut site = site_with_account_page(Access::SignedIn);
    let page = site.pages.last_mut().expect("a page");
    page.body[0].children = vec![Element::new(Tag::Served { part: ServedPart::Sessions }, "Part")];
    site.lang = "fr".into();
    site.time_zone = Some("America/New_York".into());
    site
}

/// The page, as this browser gets it: its text, and what each of its forms would end.
async fn places(s: &Server, b: &mut Browser) -> (String, Vec<String>) {
    let r = request(s.addr, "GET", "/account.html", &[("Cookie", &b.cookies())], b"").await;
    assert_eq!((r.status, r.all("cache-control")), (200, vec!["no-store"]));
    b.signin = r.sets("webcraft-signin").or(b.signin.take());
    let html = r.page_text();
    let ends = html.split("name=\"end\" value=\"").skip(1).filter_map(|rest| rest.split('"').next()).map(str::to_owned).collect();
    (html, ends)
}

async fn end(s: &Server, b: &Browser, t: &str, end: &str) -> Reply {
    let headers = [("Cookie", &*b.cookies()), ("Sec-Fetch-Site", "same-origin"), ("Content-Type", "application/x-www-form-urlencoded")];
    request(s.addr, "POST", "/_webcraft/auth/sessions", &headers, &form(&[("t", t), ("page", "account"), ("end", end)])).await
}

#[tokio::test]
async fn a_person_sees_the_days_of_their_sessions_and_ends_one_or_all_the_others() {
    let s = launch_site("sessions", site_with_sessions()).await;
    let mut here = Browser::default();
    sign_up(&s, &mut here, "ada", None).await;
    let mut others = vec![Browser::default(), Browser::default(), Browser::default()];
    for b in &mut others {
        b.post(&s, "sign-in", &[("name", "ada"), ("password", PASSWORD)]).await;
    }
    let (html, ends) = places(&s, &mut here).await;
    assert_eq!(html.matches("Signed in on").count(), 4, "{html}");
    assert_eq!((html.matches("Here, where you are now.").count(), ends.len()), (1, 4), "three others, and all of them: {html}");
    assert!(html.find("Here, where").expect("here") < html.find("Sign out there").expect("the others"), "this one is first: {html}");
    // The days are in the site's language and zone.
    let pool = sqlx::SqlitePool::connect(&format!("sqlite:{}/site.db", s.data.display())).await.expect("opens");
    let old = chrono::Utc::now().timestamp() - 20 * 24 * 60 * 60;
    sqlx::query("UPDATE _webcraft_sessions SET created = ?1").bind(old).execute(&pool).await.expect("writes");
    let day = chrono::DateTime::from_timestamp(old, 0).expect("a time").with_timezone(&chrono_tz::America::New_York);
    let (html, ends) = places(&s, &mut here).await;
    assert!(html.contains(&format!("Signed in on {} ", day.format("%-d"))), "{html}");
    assert!(html.contains(&day.format("%Y").to_string()) && !html.contains(&day.format("%B").to_string()), "a French month: {html}");

    // One ends, and the page says so and lists the rest.
    let token = here.signin.clone().expect("a cookie");
    let gone = end(&s, &here, &token, &ends[0]).await;
    let html = gone.page_text();
    assert!(gone.status == 200 && html.contains("<title>That place is signed out: Your account</title>"), "{html}");
    assert!(html.contains("<p tabindex=\"-1\" autofocus>That place is signed out.</p>") && html.contains("change your password"), "{html}");
    assert_eq!(html.matches("Signed in on").count(), 3, "{html}");
    let left = |others: Vec<Browser>| {
        let s = &s;
        async move {
            let mut n = 0;
            for b in &others {
                n += usize::from(b.me(s).await.status == 200);
            }
            n
        }
    };
    assert_eq!(left(others.clone()).await, 2);
    let again = end(&s, &here, &token, &ends[0]).await.page_text();
    assert!(again.contains("That place was signed out already."), "{again}");
    // Then all but this one.
    let html = end(&s, &here, &token, "others").await.page_text();
    assert!(html.contains("You are signed out everywhere but here.") && html.contains("You are signed in nowhere else."), "{html}");
    assert_eq!((left(others.clone()).await, here.me(&s).await.status), (0, 200));
    s.running.stop().await;
}

#[tokio::test]
async fn nobody_ends_a_session_of_someone_else() {
    let s = launch_site("sessions-else", site_with_sessions()).await;
    let (mut ada, mut ada2, mut bea) = (Browser::default(), Browser::default(), Browser::default());
    sign_up(&s, &mut ada, "ada", None).await;
    ada2.post(&s, "sign-in", &[("name", "ada"), ("password", PASSWORD)]).await;
    sign_up(&s, &mut bea, "bea", None).await;
    let (_, ends) = places(&s, &mut ada).await;
    let token = ada.signin.clone().expect("a cookie");
    let (html, _) = places(&s, &mut bea).await;
    assert_eq!(html.matches("Signed in on").count(), 1, "only her own: {html}");
    // Bea with Ada's handle and even Ada's token; Bea's "others"; a token that isn't the cookie's; another site; nobody at all.
    let mut fixed = bea.clone();
    fixed.signin = Some(token.clone());
    for r in [end(&s, &fixed, &token, &ends[0]).await, end(&s, &fixed, &token, "others").await] {
        assert_eq!(r.status, 200);
    }
    let late = end(&s, &ada, "not-the-token", "others").await;
    assert!(late.page_text().contains("nothing was done"), "{}", late.page_text());
    let cross = [("Cookie", &*ada.cookies()), ("Sec-Fetch-Site", "cross-site"), ("Content-Type", "application/x-www-form-urlencoded")];
    assert_eq!(request(s.addr, "POST", "/_webcraft/auth/sessions", &cross, &form(&[("t", &token), ("end", "others")])).await.status, 403);
    let nobody = Browser { signin: Some(token.clone()), ..Browser::default() };
    assert_eq!(end(&s, &nobody, &token, "others").await.status, 303);
    assert_eq!(request(s.addr, "GET", "/_webcraft/auth/sessions", &[], b"").await.status, 303);
    for b in [&ada, &ada2, &bea] {
        assert_eq!(b.me(&s).await.status, 200, "everyone is still signed in");
    }
    // The plain page has the same list, and the session that asks can't be ended by it.
    let plain = request(s.addr, "GET", "/_webcraft/auth/sessions", &[("Cookie", &ada.cookies())], b"").await;
    assert!(plain.status == 200 && plain.page_text().contains("<h1>Where you are signed in</h1>"), "{}", plain.page_text());
    s.running.stop().await;
}

#[tokio::test]
async fn past_the_operator_s_limit_the_place_used_longest_ago_is_signed_out() {
    let data = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("local-most-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    let mut options = Options::new("127.0.0.1:0".parse().expect("an address"), data.clone());
    options.limits.set_posts(0, 0);
    options.limits.sign_in_sessions = Some(3);
    let running = start(site(SignUp::Open), options).await.expect("starts");
    let s = Server { addr: running.addr(), running, data, log: Arc::default() };
    let mut all = vec![Browser::default()];
    sign_up(&s, &mut all[0], "ada", None).await;
    let mut bea = Browser::default();
    sign_up(&s, &mut bea, "bea", None).await;
    let pool = sqlx::SqlitePool::connect(&format!("sqlite:{}/site.db", s.data.display())).await.expect("opens");
    for _ in 0..3 {
        // Each a minute older than the next.
        sqlx::query("UPDATE _webcraft_sessions SET last_used = last_used - 60").execute(&pool).await.expect("writes");
        let mut b = Browser::default();
        b.post(&s, "sign-in", &[("name", "ada"), ("password", PASSWORD)]).await;
        all.push(b);
    }
    let mut said = Vec::new();
    for b in &all {
        said.push(b.me(&s).await.status);
    }
    assert_eq!((said, bea.me(&s).await.status), (vec![401, 200, 200, 200], 200), "the oldest of hers, and nobody else's");
    s.running.stop().await;
}
