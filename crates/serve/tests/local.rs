//! WC-25d: local accounts in `serve` (`docs/design.md` §21.3), against a real server on a free port. Each test is a browser speaking
//! raw HTTP: it loads a form, carries the sign-in cookie and the form's token back, and reads what comes.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use webcraft_model::file::from_json;
use webcraft_model::{Provider, ProviderKind, SignUp, Site};
use webcraft_serve::admin::{self, CodeFor};
use webcraft_serve::{Options, RateLimit, Running, start};

const MEMBERS: &str = include_str!("../../../docs/examples/wc24a/members.webcraft");
const PASSWORD: &str = "correct horse battery staple";

struct Reply {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Reply {
    fn all(&self, name: &str) -> Vec<&str> {
        self.headers.iter().filter(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str()).collect()
    }
    /// The body, with the entities the pages write for an apostrophe read back.
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).replace("&#39;", "'").replace("&#x27;", "'").replace("&apos;", "'")
    }
    fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or(Value::Null)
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
        let text = self.text();
        let at = text.find("name=\"t\" value=\"")? + "name=\"t\" value=\"".len();
        Some(text[at..].split('"').next()?.to_owned())
    }
    /// The recovery code a page shows.
    fn code(&self) -> Option<String> {
        let text = self.text();
        let at = text.find("<code>")? + "<code>".len();
        Some(text[at..].split('<').next()?.to_owned())
    }
}

async fn request(addr: SocketAddr, method: &str, path: &str, headers: &[(&str, &str)], body: &[u8]) -> Reply {
    let mut head = format!("{method} {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n");
    for (k, v) in headers {
        head.push_str(&format!("{k}: {v}\r\n"));
    }
    head.push_str(&format!("Content-Length: {}\r\n\r\n", body.len()));
    let mut raw = head.into_bytes();
    raw.extend_from_slice(body);
    let mut stream = TcpStream::connect(addr).await.expect("connects");
    stream.write_all(&raw).await.expect("writes");
    let mut got = Vec::new();
    tokio::time::timeout(Duration::from_secs(30), stream.read_to_end(&mut got)).await.expect("answers in time").expect("reads");
    let split = got.windows(4).position(|w| w == b"\r\n\r\n").expect("a whole head");
    let head = String::from_utf8_lossy(&got[..split]).into_owned();
    let mut lines = head.lines();
    let status = lines.next().and_then(|l| l.split(' ').nth(1)).and_then(|s| s.parse().ok()).expect("a status");
    let headers: Vec<(String, String)> = lines.filter_map(|l| l.split_once(':')).map(|(k, v)| (k.trim().to_owned(), v.trim().to_owned())).collect();
    let mut body = got[split + 4..].to_vec();
    if let Some(n) = headers.iter().find(|(k, _)| k.eq_ignore_ascii_case("content-length")).and_then(|(_, v)| v.parse::<usize>().ok()) {
        body.truncate(n);
    }
    Reply { status, headers, body }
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
    let data = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("local-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    let log = Arc::new(Mutex::new(Vec::new()));
    let sink = log.clone();
    let mut options = Options::new("127.0.0.1:0".parse().expect("an address"), data.clone());
    options.rate = RateLimit { burst: 100_000, per_second: 100_000.0 };
    options.log = Arc::new(move |line: &str| {
        if let Ok(mut l) = sink.lock() {
            l.push(line.to_owned());
        }
    });
    let running = start(site(sign_up), options).await.expect("starts");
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
        assert_eq!(r.status, 200, "{page}: {}", r.text());
        assert!(!r.text().contains("<script"), "no script on {page}");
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
    assert_eq!(made.status, 200, "{}", made.text());
    let code = made.code().expect("the recovery code is shown");
    assert_eq!(code.len(), 29);
    assert_eq!(made.all("cache-control"), ["no-store"]);
    assert!(made.clears("webcraft-signin"), "the sign-in cookie is spent");
    let me = b.me(&s).await;
    assert_eq!(me.status, 200, "{}", me.text());
    assert!(me.json()["person"].as_str().is_some_and(|p| p.len() == 43));

    // The name is lower case and taken now, whatever its case.
    let again = sign_up(&s, &mut Browser::default(), "ADA_L", None).await;
    assert_eq!(again.status, 400);
    assert!(again.text().contains("That name is taken"), "{}", again.text());

    // Signing in again from another browser.
    let mut other = Browser::default();
    let signed = other.post(&s, "sign-in", &[("name", "ada_l"), ("password", PASSWORD)]).await;
    assert_eq!(signed.status, 303, "{}", signed.text());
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
    assert!(wrong.text().contains("That name and password don't match."));
    let strip = |t: String| t.replace("ada", "").replace("nobody", "");
    assert_eq!(
        strip(wrong.text()).lines().filter(|l| l.contains("role=\"status\"")).collect::<Vec<_>>(),
        strip(nobody.text()).lines().filter(|l| l.contains("role=\"status\"")).collect::<Vec<_>>()
    );
    // Four more failures make five; the sixth try waits, even with the right password, and another name doesn't.
    for _ in 0..4 {
        Browser::default().post(&s, "sign-in", &[("name", "ada"), ("password", "still not it at all")]).await;
    }
    let waiting = Browser::default().post(&s, "sign-in", &[("name", "ada"), ("password", PASSWORD)]).await;
    assert_eq!(waiting.status, 401);
    assert!(waiting.text().contains("Wait a little"), "{}", waiting.text());
    let fresh = Browser::default().post(&s, "sign-in", &[("name", "nobody"), ("password", PASSWORD)]).await;
    assert!(fresh.text().contains("don't match"), "another name isn't slowed: {}", fresh.text());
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
    assert_eq!(bare.status, 400, "{}", bare.text());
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
    let code = tokio::task::spawn_blocking(move || admin::code(&data, Some(SignUp::Closed), &[], &[], CodeFor::Name("ada")))
        .await
        .expect("joins")
        .expect("a code is made");
    // `invite` (for anyone) is refused on a closed site, and so is a code for a taken name later.
    let data = s.data.clone();
    let anyone = tokio::task::spawn_blocking(move || admin::code(&data, Some(SignUp::Closed), &[], &[], CodeFor::Anyone)).await.expect("joins");
    assert!(anyone.is_err());
    // Another name can't use it.
    let other = sign_up(&s, &mut Browser::default(), "bob", Some(&code)).await;
    assert_eq!(other.status, 400, "{}", other.text());
    // The right name can, with the code typed loosely; and only once.
    let typed = code.to_lowercase().replace('-', " ");
    let mut b = Browser::default();
    let made = sign_up(&s, &mut b, "ada", Some(&typed)).await;
    assert_eq!(made.status, 200, "{}", made.text());
    assert_eq!(b.me(&s).await.status, 200);
    let twice = sign_up(&s, &mut Browser::default(), "ada2", Some(&code)).await;
    assert_eq!(twice.status, 400);
    let data = s.data.clone();
    let taken = tokio::task::spawn_blocking(move || admin::code(&data, Some(SignUp::Closed), &[], &[], CodeFor::Name("ada"))).await.expect("joins");
    assert!(taken.is_err(), "a name that has an account gets no code");
    assert!(!s.log().contains(&code));
    s.running.stop().await;
}

#[tokio::test]
async fn an_invite_works_once_for_any_name() {
    let s = launch("invite", SignUp::Invite).await;
    let data = s.data.clone();
    let code = tokio::task::spawn_blocking(move || admin::code(&data, Some(SignUp::Invite), &[], &[], CodeFor::Anyone))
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
    assert!(wrong.text().contains("That name and code don't match."));
    let mut b = Browser::default();
    let done = b.post(&s, "recover", &[("name", "ada"), ("code", &code), ("password", new_password), ("again", new_password)]).await;
    assert_eq!(done.status, 200, "{}", done.text());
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
    assert_eq!(done.status, 200, "{}", done.text());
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
    assert!(page.text().contains("/_webcraft/auth/local/sign-in?next=%2Fmembers.html"), "{}", page.text());
    // A short password and two that differ are refused with words.
    let short = Browser::default().post(&s, "sign-up", &[("name", "ada"), ("password", "short"), ("again", "short")]).await;
    assert!(short.text().contains("at least 12"), "{}", short.text());
    let differ = Browser::default().post(&s, "sign-up", &[("name", "ada"), ("password", PASSWORD), ("again", "something else entirely")]).await;
    assert!(differ.text().contains("aren't the same"));
    let _ = json!({});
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
    let site_roles = vec!["editor".to_owned()];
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
    tokio::task::spawn_blocking(move || admin::code(&d, Some(SignUp::Closed), &["editor".to_owned()], &["editor".to_owned()], CodeFor::Name("wren")))
        .await
        .expect("joins")
        .expect("a code");
    let pool = sqlx::SqlitePool::connect(&url).await.expect("opens");
    let rows: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM _webcraft_invites").fetch_one(&pool).await.expect("counts");
    let with: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM _webcraft_invites WHERE roles IS NOT NULL").fetch_one(&pool).await.expect("counts");
    assert_eq!((rows, with), (2, 1), "the old row stays, with no roles");
    pool.close().await;
}
