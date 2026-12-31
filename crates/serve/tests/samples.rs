//! The sample sites of `samples/` (`docs/design.md` §39): each one opens, exports and is served, and the CRM does what its page says,
//! against a real server on a free port. Every person here is made up, at `example.org`.

mod common;

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use common::{Reply, exchange, open as unlock, parse, public, request_bytes, secret};
use pgp::composed::SignedSecretKey;
use webcraft_export::check::{Problem, check};
use webcraft_export::local_refs;
use webcraft_model::file::from_json;
use webcraft_model::{Access, Backend, NodeKind, Profile, ProviderKind, Response, SignUp, Site};
use webcraft_serve::{Options, Running, start};

const PASSWORD: &str = "correct horse battery staple";
/// The id of no row, shaped as one.
const NOBODY: &str = "00000000000000000000000000000000";
/// The CRM's flows for the sales team, each with a form that would pass its checks if the sender were allowed and its contact were there.
const STAFF: [(&str, &[(&str, &str)]); 10] = [
    ("/contacts/add", &[("name", "Ada Park")]),
    ("/contacts/log", &[("contact", NOBODY), ("how", "Call"), ("day", "2027-01-05"), ("note", "Hello")]),
    ("/deals/add", &[("contact", NOBODY), ("title", "Posters"), ("amount", "120"), ("stage", "New"), ("expected", "2027-02-10")]),
    ("/deals/new", &[("contact", NOBODY), ("title", "Posters"), ("amount", "120"), ("stage", "New"), ("expected", "2027-02-10")]),
    ("/contacts/change", &[("contact", NOBODY), ("name", "Ada Park")]),
    ("/contacts/remove", &[("contact", NOBODY)]),
    (
        "/deals/change",
        &[("deal", NOBODY), ("contact", NOBODY), ("title", "Posters"), ("amount", "120"), ("stage", "Won"), ("expected", "2027-02-10")],
    ),
    ("/deals/take", &[("deal", NOBODY)]),
    ("/deals/remove", &[("deal", NOBODY)]),
    ("/requests/remove", &[("request", NOBODY)]),
];

/// Every `.webcraft` file of `samples/`, one folder down.
fn samples() -> Vec<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../samples");
    let inside = |dir: &Path| -> Vec<PathBuf> { std::fs::read_dir(dir).expect("a folder").map(|e| e.expect("an entry").path()).collect() };
    let mut files: Vec<PathBuf> = inside(&root).iter().filter(|p| p.is_dir()).flat_map(|p| inside(p)).collect();
    files.retain(|p| p.extension().is_some_and(|e| e == "webcraft"));
    files.sort();
    files
}

fn open(file: &Path) -> Site {
    let text = std::fs::read_to_string(file).expect("reads");
    from_json(&text).unwrap_or_else(|why| panic!("{}: {why}", file.display()))
}

struct Server {
    running: Running,
    addr: SocketAddr,
    data: PathBuf,
    /// Opens what the site seals.
    key: SignedSecretKey,
    /// What a connection begins with: Tor's line, on an onion service.
    first: &'static str,
}

/// Serves `site` as `webcraft-cli serve` would from `file`: with the files of the folder it is in. A key is in place to seal to, since a site
/// that seals what it is sent isn't served without one.
async fn launch(name: &str, site: Site, file: &Path) -> Server {
    let data = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("samples-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    let key = secret(1);
    std::fs::create_dir_all(data.join("seal")).expect("makes the folder");
    std::fs::write(data.join("seal/tips.pub.asc"), public(&key)).expect("writes the key");
    let onion = site.profile == Profile::Onion;
    let mut options = Options::new("127.0.0.1:0".parse().expect("an address"), data.clone());
    options.onion = onion;
    options.assets = Some(webcraft_serve::assets_of(file));
    options.limits.set_posts(0, 0);
    options.log = Arc::new(|_: &str| {});
    let running = start(site, options).await.unwrap_or_else(|why| panic!("{name}: {why}"));
    let addr = running.addr();
    Server { running, addr, data, key, first: if onion { "PROXY TCP6 fc00:dead:beef:4dad::1:2 ::1 65535 80\r\n" } else { "" } }
}

/// A sample whose staff sign in, with sign-up opened so a test can make an account; the sample itself gives accounts by code only.
async fn staffed(sample: &str, name: &str) -> Server {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../samples/{sample}/{sample}.webcraft"));
    let mut site = open(&file);
    let kinds: Vec<&ProviderKind> = site.backend.auth.iter().map(|p| &p.kind).collect();
    let by_code = matches!(kinds[..], [ProviderKind::Local { sign_up: SignUp::Closed | SignUp::Invite }]);
    assert!(by_code, "a stranger can't make an account: {kinds:?}");
    site.backend.auth[0].kind = ProviderKind::Local { sign_up: SignUp::Open };
    launch(name, site, &file).await
}

async fn crm(name: &str) -> Server {
    staffed("crm", name).await
}

impl Server {
    async fn request(&self, method: &str, path: &str, headers: &[(&str, &str)], body: &[u8]) -> Reply {
        let mut raw = self.first.as_bytes().to_vec();
        raw.extend(request_bytes(method, path, headers, body));
        // On the heap: a long test awaits hundreds of these, and its own future has to fit the stack of its thread.
        parse(&Box::pin(exchange(self.addr, &raw)).await, false)
    }

    async fn get(&self, path: &str, cookie: &str) -> Reply {
        self.request("GET", path, &[("Cookie", cookie)], b"").await
    }

    async fn post(&self, path: &str, cookie: &str, pairs: &[(&str, &str)]) -> Reply {
        let body = form_urlencoded::Serializer::new(String::new()).extend_pairs(pairs).finish();
        let headers = [("Cookie", cookie), ("Sec-Fetch-Site", "same-origin"), ("Content-Type", "application/x-www-form-urlencoded")];
        self.request("POST", path, &headers, body.as_bytes()).await
    }

    /// Sends a form with a file in its field `photo`.
    async fn post_with_photo(&self, path: &str, cookie: &str, pairs: &[(&str, &str)], photo: &[u8]) -> Reply {
        let edge = "an-edge-that-is-in-no-photo";
        let mut form = Vec::new();
        for (name, value) in pairs {
            form.extend(format!("--{edge}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n").as_bytes());
        }
        form.extend(format!("--{edge}\r\nContent-Disposition: form-data; name=\"photo\"; filename=\"a.jpg\"\r\n\r\n").as_bytes());
        form.extend(photo);
        form.extend(format!("\r\n--{edge}--\r\n").as_bytes());
        let kind = format!("multipart/form-data; boundary={edge}");
        self.request("POST", path, &[("Cookie", cookie), ("Sec-Fetch-Site", "same-origin"), ("Content-Type", &kind)], &form).await
    }

    /// Adds a contact and gives the address of its page.
    async fn contact(&self, cookie: &str, name: &str) -> String {
        let added = self.post("/contacts/add", cookie, &[("name", name), ("company", "Lantern Cafe"), ("email", ""), ("phone", "")]).await;
        assert_eq!(added.status, 303, "{}", added.text());
        added.header("location").expect("the contact's page").to_owned()
    }

    /// What the hidden field `name` of the page `path` holds.
    async fn hidden(&self, path: &str, cookie: &str, name: &str) -> String {
        let page = self.get(path, cookie).await.text();
        let start = format!("name=\"{name}\" value=\"");
        page.split_once(&start).and_then(|(_, rest)| rest.split('"').next()).unwrap_or_else(|| panic!("no {name} in {page}")).to_owned()
    }

    /// Follows every address of the site's own that `page` holds, as a browser that was given the page at `at` would.
    async fn follow_all(&self, at: &str, page: &Reply, cookie: &str) {
        let text = page.text();
        let parts = text.split([' ', '\n']).filter_map(|p| p.strip_prefix("href=\"").or_else(|| p.strip_prefix("src=\"")));
        let found: Vec<&str> = parts.filter_map(|p| p.split('"').next()).filter(|a| !a.contains(':') && !a.starts_with(['#', '?'])).collect();
        assert!(found.iter().any(|a| a.ends_with("style.css")), "{at}: {text}");
        let folder = at.rsplit_once('/').map_or("", |(folder, _)| folder);
        for address in found {
            let whole = if address.starts_with('/') { address.to_owned() } else { format!("{folder}/{address}") };
            let status = self.get(&whole, cookie).await.status;
            assert_eq!(status, 200, "{address:?} on the page at {at}");
        }
    }

    /// The form of the page `path` as a browser that opened it and changed nothing would send it: its address and its fields.
    async fn as_opened(&self, path: &str, cookie: &str) -> (String, Vec<(String, String)>) {
        let page = self.get(path, cookie).await.text();
        let read = |tag: &str, name: &str| tag.split_once(&format!(" {name}=\"")).and_then(|(_, rest)| Some(plain(rest.split('"').next()?)));
        let main = page.split_once("<main").expect("a main").1;
        let mut fields: Vec<(String, String)> = Vec::new();
        for tag in main.split('<').filter(|t| ["input ", "select ", "option ", "textarea "].iter().any(|start| t.starts_with(start))) {
            // What a text area starts with stands in it, after a line break that a browser leaves out.
            let area = || plain(tag.strip_prefix("textarea ")?.split_once('>')?.1).strip_prefix('\n').map(str::to_owned);
            let (name, value) = (read(tag, "name"), read(tag, "value").or_else(area).unwrap_or_default());
            match name {
                Some(name) => fields.push((name, value)),
                // The option chosen is its list's value.
                None if tag.contains(" selected") => fields.last_mut().expect("a list").1 = value,
                None => {}
            }
        }
        (main.split("<form").nth(1).and_then(|f| read(f, "action")).expect("a form"), fields)
    }

    /// The form on the page that the first link starting with `start` on `list` opens.
    async fn opened_from(&self, list: &str, cookie: &str, start: &str) -> (String, Vec<(String, String)>) {
        let page = self.get(list, cookie).await.text();
        let id =
            page.split_once(&format!("href=\"{start}")).and_then(|(_, rest)| rest.split('"').next()).unwrap_or_else(|| panic!("no {start}: {page}"));
        self.as_opened(&format!("{start}{id}"), cookie).await
    }

    async fn send(&self, cookie: &str, (path, fields): &(String, Vec<(String, String)>)) -> Reply {
        let pairs: Vec<(&str, &str)> = fields.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
        self.post(path, cookie, &pairs).await
    }

    async fn count(&self, table: &str) -> i64 {
        let pool = sqlx::SqlitePool::connect(&format!("sqlite://{}", self.data.join("site.db").display())).await.expect("opens");
        let sql = sqlx::AssertSqlSafe(format!("SELECT COUNT(*) FROM \"{table}\""));
        let n: i64 = sqlx::query_scalar(sql).fetch_one(&pool).await.expect("counts");
        pool.close().await;
        n
    }

    /// The one mail the owner was sent: it says that something came, never what.
    fn only_mail(&self) -> String {
        let mails: Vec<PathBuf> = std::fs::read_dir(self.data.join("outbox")).expect("an outbox").map(|e| e.expect("an entry").path()).collect();
        assert_eq!(mails.len(), 1);
        std::fs::read_to_string(&mails[0]).expect("reads")
    }

    /// Makes an account and gives the cookie of its session.
    async fn sign_up(&self, name: &str) -> String {
        let path = "/_webcraft/auth/local/sign-up";
        let page = self.get(path, "").await;
        let browser = format!("webcraft-signin={}", cookie(&page, "webcraft-signin"));
        let text = page.text();
        let token = text.split_once("name=\"t\" value=\"").and_then(|(_, rest)| rest.split('"').next()).expect("a token");
        let made = self.post(path, &browser, &[("t", token), ("name", name), ("password", PASSWORD), ("again", PASSWORD)]).await;
        assert_eq!(made.status, 200, "{}", made.text());
        format!("webcraft-session={}", cookie(&made, "webcraft-session"))
    }

    async fn seller(&self, name: &'static str) -> String {
        self.staff(name, "sales").await
    }

    /// Makes an account and gives it `role`, as `webcraft-cli people grant` does.
    async fn staff(&self, name: &'static str, role: &'static str) -> String {
        let session = self.sign_up(name).await;
        let data = self.data.clone();
        tokio::task::spawn_blocking(move || {
            let who = webcraft_serve::admin::list(&data).expect("lists").into_iter().find(|p| p.name.as_deref() == Some(name)).expect("the account");
            let site = Backend { roles: vec![role.to_owned()], ..Backend::default() };
            webcraft_serve::admin::grant(&data, &site, &who.id, role).expect("granted");
        })
        .await
        .expect("joins");
        session
    }
}

/// An attribute's text as a browser reads it.
fn plain(text: &str) -> String {
    [("<wbr>", ""), ("&#10;", "\n"), ("&lt;", "<"), ("&gt;", ">"), ("&quot;", "\""), ("&#39;", "'"), ("&#x27;", "'"), ("&amp;", "&")]
        .iter()
        .fold(text.to_owned(), |t, (a, b)| t.replace(a, b))
}

fn set(form: &mut (String, Vec<(String, String)>), name: &str, value: &str) {
    form.1.iter_mut().find(|(n, _)| n == name).expect("the field").1 = value.to_owned();
}

fn cookie(reply: &Reply, name: &str) -> String {
    let start = format!("{name}=");
    reply.all("set-cookie").iter().find_map(|c| c.strip_prefix(&start)?.split(';').next()).expect("the cookie").to_owned()
}

#[tokio::test]
async fn every_sample_is_served_and_has_nothing_to_mend() {
    let files = samples();
    assert!(!files.is_empty());
    for file in files {
        let name = file.file_stem().and_then(|s| s.to_str()).expect("a name").to_owned();
        let site = open(&file);
        webcraft_export::export(&site).unwrap_or_else(|why| panic!("{name}: {why}"));
        // That a page needs `serve` is not something to mend.
        let mend: Vec<Problem> = check(&site).into_iter().filter(|p| !matches!(p, Problem::DataPage { .. })).collect();
        assert!(mend.is_empty(), "{name}: {mend:?}");
        // Everything a stranger may open is there: each page that needs no row or answer to draw, and each file
        // a page names.
        let open_page = |p: &&webcraft_model::Page| p.access == Access::Anyone && p.item.is_none() && p.inputs.is_empty();
        let mut paths: Vec<String> = site.pages.iter().filter(open_page).map(|p| format!("/{}.html", p.slug)).collect();
        paths.extend(local_refs(&site).into_iter().map(|r| format!("/{}", r.file)));
        paths.push("/".to_owned());
        let s = launch(&format!("open-{name}"), site, &file).await;
        for path in paths {
            assert_eq!(s.get(&path, "").await.status, 200, "{name}: {path}");
        }
        s.running.stop().await;
    }
}

#[tokio::test]
async fn a_request_for_a_quote_is_read_by_the_sales_team_and_nobody_else() {
    let s = crm("crm-request").await;
    let asked = [("name", "Ada <b>Park</b>"), ("email", "ada@example.org"), ("company", ""), ("message", "200 posters\nby March")];
    assert_eq!(s.post("/quote", "", &asked).await.status, 200);

    let out = s.get("/leads.html", "").await;
    assert_eq!(out.status, 303);
    assert!(out.header("location").is_some_and(|l| l.starts_with("/_webcraft/auth/sign-in")));
    let member = s.sign_up("sam").await;
    let refused = s.get("/leads.html", &member).await;
    assert!(refused.status == 403 && !refused.text().contains("ada@example.org"), "{}", refused.text());

    let seller = s.seller("kit").await;
    let read = s.get("/leads.html", &seller).await;
    assert_eq!(read.status, 200);
    for shown in ["Ada &lt;b&gt;Park&lt;/b&gt;", "ada@example.org", "200 posters<br>by March"] {
        assert!(read.text().contains(shown), "{shown} in {}", read.text());
    }

    let mail = s.only_mail();
    assert!(!mail.contains("Ada") && !mail.contains("example.org") && !mail.contains("posters"), "{mail}");
    s.running.stop().await;
}

#[tokio::test]
async fn no_page_or_flow_of_the_crm_answers_someone_without_the_role() {
    let s = crm("crm-refused").await;
    let kit = s.seller("kit").await;
    let ada = s.contact(&kit, "Ada Park").await;
    let id = ada.rsplit('/').next().expect("an id");
    let member = s.sign_up("sam").await;
    for who in ["", member.as_str()] {
        let refused = if who.is_empty() { 303 } else { 403 };
        for (path, sent) in STAFF {
            // The contact that is there, so nothing but who is asking stops it.
            let sent: Vec<(&str, &str)> = sent.iter().map(|(k, v)| (*k, if *k == "contact" { id } else { *v })).collect();
            assert_eq!(s.post(path, who, &sent).await.status, refused, "{path}");
        }
        for page in [
            "/leads.html",
            "/contacts.html",
            "/deals.html",
            "/deal-add.html",
            "/board.html",
            "/mine.html",
            "/calendar.html",
            ada.as_str(),
            &format!("/contact-edit/{id}"),
            &format!("/contact-remove/{id}"),
        ] {
            let r = s.get(page, who).await;
            assert!(r.status == refused && !r.text().contains("Ada Park"), "{page}: {}", r.text());
        }
    }
    assert_eq!((s.count("contacts").await, s.count("activities").await, s.count("deals").await), (1, 0, 0));
    // Nor does another site's page that a seller has open: the browser says where a form came from.
    let headers = [("Cookie", kit.as_str()), ("Sec-Fetch-Site", "cross-site"), ("Content-Type", "application/x-www-form-urlencoded")];
    let sent = s.request("POST", "/contacts/remove", &headers, format!("contact={id}").as_bytes()).await;
    assert_eq!((sent.status, s.count("contacts").await), (403, 1));
    s.running.stop().await;
}

#[tokio::test]
async fn a_contacts_page_is_reached_from_the_list_and_has_its_own_history_and_deals() {
    let s = crm("crm-contact").await;
    let kit = s.seller("kit").await;
    let (ada, bo) = (s.contact(&kit, "Ada <i>Park</i>").await, s.contact(&kit, "Bo Reyes").await);
    let list = s.get("/contacts.html", &kit).await.text();
    assert!(list.contains(&format!("<a href=\"{ada}\">Ada &lt;i&gt;Park&lt;/i&gt;</a>")) && list.contains(&bo), "each opens from the list: {list}");

    for (who, day, note) in [(&ada, "2027-01-05", "Wants matte paper"), (&ada, "2027-01-09", "Sent a sample"), (&bo, "2027-01-06", "Left a message")]
    {
        // The form on the page says whose page it is: what a browser would send back.
        let id = s.hidden(who, &kit, "contact").await;
        let logged = s.post("/contacts/log", &kit, &[("contact", &id), ("how", "Call"), ("day", day), ("note", note)]).await;
        assert_eq!((logged.status, logged.header("location")), (303, Some(who.as_str())), "back to the page it was sent from: {}", logged.text());
    }
    let id = s.hidden(&ada, &kit, "contact").await;
    let deal = [("contact", id.as_str()), ("title", "Spring posters"), ("amount", "120.5"), ("stage", "Quoted"), ("expected", "2027-02-10")];
    assert_eq!(s.post("/deals/add", &kit, &deal).await.header("location"), Some(ada.as_str()));

    let page = s.get(&ada, &kit).await;
    // Its address is a folder down, and what it links to still opens.
    s.follow_all(&ada, &page, &kit).await;
    let page = page.text();
    let (newest, oldest) = (page.find("Sent a sample"), page.find("Wants matte paper"));
    assert!(newest.is_some() && newest < oldest, "newest first: {page}");
    // A label and its value may be on two lines of the HTML, which a browser shows as one.
    let read = page.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(read.contains("Written by: kit") && read.contains("Spring posters"), "{page}");
    assert!(!page.contains("Left a message") && !page.contains("Bo Reyes"), "another contact's history: {page}");
    let page = s.get(&bo, &kit).await.text();
    assert!(page.contains("Left a message") && !page.contains("Spring posters"), "{page}");
    assert!(page.contains("<title>Bo Reyes, contact</title>"), "a tab says whose page it is: {page}");
    s.running.stop().await;
}

#[tokio::test]
async fn nothing_is_kept_or_changed_for_a_row_that_is_not_there() {
    let s = crm("crm-missing").await;
    let kit = s.seller("kit").await;
    for (path, sent) in STAFF.iter().filter(|(path, _)| *path != "/contacts/add") {
        // A contact that was chosen from a list and has gone since is said in words: the list can be opened again.
        let status = if *path == "/deals/new" { 400 } else { 404 };
        assert_eq!(s.post(path, &kit, sent).await.status, status, "{path}");
    }
    assert_eq!((s.count("activities").await, s.count("deals").await), (0, 0));
    assert_eq!(s.get(&format!("/contact/{NOBODY}"), &kit).await.status, 404);
    s.running.stop().await;
}

#[tokio::test]
async fn a_deal_is_listed_under_its_month_and_on_the_calendar_with_its_contacts_name() {
    let s = crm("crm-deals").await;
    let kit = s.seller("kit").await;
    let ada = s.contact(&kit, "Ada Park").await;
    let id = s.hidden(&ada, &kit, "contact").await;
    for (title, expected) in [("Zine run", "2027-03-02"), ("Spring posters", "2027-02-10")] {
        let deal = [("contact", id.as_str()), ("title", title), ("amount", "120"), ("stage", "New"), ("expected", expected)];
        assert_eq!(s.post("/deals/add", &kit, &deal).await.status, 303, "{title}");
    }
    let list = s.get("/deals.html", &kit).await.text();
    let places: Vec<Option<usize>> = ["February 2027", "Spring posters", "March 2027", "Zine run"].iter().map(|t| list.find(t)).collect();
    assert!(places.iter().all(Option::is_some) && places.is_sorted(), "by month, soonest first: {list}");
    let named = format!("<a href=\"{ada}\">Ada Park</a>");
    assert_eq!(list.matches(&named).count(), 2, "each names its contact, from the contact's own row: {list}");

    let month = s.get("/calendar.html?month=2027-02", &kit).await.text();
    assert!(month.contains("Spring posters") && !month.contains("Zine run"), "{month}");
    let link = month.split_once("href=\"/deal/").and_then(|(_, rest)| rest.split('"').next()).expect("a link to the deal");
    let deal = s.get(&format!("/deal/{link}"), &kit).await;
    s.follow_all(&format!("/deal/{link}"), &deal, &kit).await;
    assert!(deal.status == 200 && deal.text().contains("Spring posters") && deal.text().contains(&named), "{}", deal.text());
    assert_eq!(s.get(&format!("/deal/{link}"), "").await.status, 303, "a deal's own page is for the sales team too");
    s.running.stop().await;
}

#[tokio::test]
async fn a_contact_and_a_deal_are_changed_from_what_they_hold() {
    let s = crm("crm-change").await;
    let kit = s.seller("kit").await;
    let ada = s.contact(&kit, "Ada \"A\" <Park>").await;
    let id = ada.rsplit('/').next().expect("an id").to_owned();
    let deal = [("contact", id.as_str()), ("title", "Spring posters"), ("amount", "120.5"), ("stage", "Quoted"), ("expected", "2027-02-10")];
    assert_eq!(s.post("/deals/add", &kit, &deal).await.status, 303);
    let page = s.get(&ada, &kit).await.text();
    let to = |start: &str| page.split_once(&format!("href=\"{start}")).and_then(|(_, rest)| rest.split('"').next()).expect("a link").to_owned();
    assert_eq!(to("/contact-edit/"), id, "the page links to its own change page");
    let deal = to("/deal/");

    // Opened and sent as it is, a form changes nothing.
    let edit = format!("/contact-edit/{id}");
    let mut form = s.as_opened(&edit, &kit).await;
    let held = [("contact", id.as_str()), ("name", "Ada \"A\" <Park>"), ("company", "Lantern Cafe"), ("email", ""), ("phone", "")];
    assert_eq!(form, ("/contacts/change".to_owned(), held.map(|(k, v)| (k.to_owned(), v.to_owned())).to_vec()));
    let sent = s.send(&kit, &form).await;
    assert_eq!((sent.status, sent.header("location")), (303, Some(ada.as_str())), "{}", sent.text());
    assert_eq!(s.get(&ada, &kit).await.text(), page);

    // A value is changed, one is given and one is taken away; a name can't be.
    for (name, value) in [("name", "Ada Reyes"), ("company", ""), ("phone", "555 0100")] {
        set(&mut form, name, value);
    }
    assert_eq!(s.send(&kit, &form).await.status, 303);
    let now = s.as_opened(&edit, &kit).await;
    assert_eq!(now, form);
    set(&mut form, "name", "");
    assert_eq!(s.send(&kit, &form).await.status, 400);
    assert_eq!(s.as_opened(&edit, &kit).await, now, "nothing of a refused form is kept");

    let edit = format!("/deal-edit/{deal}");
    let mut form = s.as_opened(&edit, &kit).await;
    let held = [
        ("deal", deal.as_str()),
        ("contact", &id),
        ("title", "Spring posters"),
        ("amount", "120.5"),
        ("stage", "Quoted"),
        ("expected", "2027-02-10"),
    ];
    assert_eq!(form.1, held.map(|(k, v)| (k.to_owned(), v.to_owned())));
    set(&mut form, "stage", "Won");
    assert_eq!(s.send(&kit, &form).await.header("location"), Some(format!("/deal/{deal}").as_str()));
    let page = s.get(&format!("/deal/{deal}"), &kit).await.text();
    // Its contact was chosen when the form opened, and stays.
    assert!(page.contains("Won") && page.contains(&format!("<a href=\"{ada}\">Ada Reyes</a>")), "{page}");
    assert_eq!((s.count("contacts").await, s.count("deals").await), (1, 1));
    s.running.stop().await;
}

#[tokio::test]
async fn a_deal_is_added_for_a_contact_chosen_by_name_and_given_to_another() {
    let s = crm("crm-choose").await;
    let kit = s.seller("kit").await;
    let (cy, ada) = (s.contact(&kit, "Cy Bell").await, s.contact(&kit, "ada park").await);
    let id = |at: &str| at.rsplit('/').next().expect("an id").to_owned();
    let page = s.get("/deal-add.html", &kit).await;
    s.follow_all("/deal-add.html", &page, &kit).await;
    let page = page.text();
    let places: Vec<Option<usize>> =
        ["Choose a contact".to_owned(), format!("{}\">ada park", id(&ada)), format!("{}\">Cy Bell", id(&cy))].iter().map(|t| page.find(t)).collect();
    assert!(places.iter().all(Option::is_some) && places.is_sorted(), "nobody first, then by name: {page}");

    let mut form = s.as_opened("/deal-add.html", &kit).await;
    for (name, value) in [("title", "Zine run"), ("amount", "80"), ("stage", "New"), ("expected", "2027-03-02")] {
        set(&mut form, name, value);
    }
    let sent = s.send(&kit, &form).await;
    assert_eq!((sent.status, s.count("deals").await), (400, 0), "nobody was chosen: {}", sent.text());
    set(&mut form, "contact", &id(&ada));
    let sent = s.send(&kit, &form).await;
    let deal = sent.header("location").expect("the deal's page").to_owned();
    assert!(sent.status == 303 && s.get(&deal, &kit).await.text().contains(&format!("<a href=\"{ada}\">ada park</a>")), "{}", sent.text());

    let mut form = s.as_opened(&deal.replace("/deal/", "/deal-edit/"), &kit).await;
    set(&mut form, "contact", &id(&cy));
    assert_eq!(s.send(&kit, &form).await.header("location"), Some(deal.as_str()));
    assert!(s.get(&deal, &kit).await.text().contains(&format!("<a href=\"{cy}\">Cy Bell</a>")));
    assert!(!s.get(&ada, &kit).await.text().contains("Zine run"), "it moved");
    s.running.stop().await;
}

#[tokio::test]
async fn the_board_has_each_deal_under_its_stage_with_what_the_stage_is_worth() {
    let s = crm("crm-board").await;
    let kit = s.seller("kit").await;
    let board = async || {
        let page = s.get("/board.html", &kit).await;
        s.follow_all("/board.html", &page, &kit).await;
        // What stands under each stage's heading, up to the next one's.
        let text = page.text().split_whitespace().collect::<Vec<_>>().join(" ");
        text.split("<h2").skip(1).map(str::to_owned).collect::<Vec<String>>()
    };
    let none = board().await;
    assert_eq!(none.len(), 5);
    assert!(none.iter().all(|c| c.contains("None.") && c.contains("Deals: 0") && c.contains("Worth: 0")), "{none:?}");

    let ada = s.contact(&kit, "Ada Park").await;
    let id = s.hidden(&ada, &kit, "contact").await;
    for (title, stage, amount) in [("Spring posters", "Quoted", "120.1"), ("Zine run", "Quoted", "80.2"), ("Stickers", "New", "15")] {
        let deal = [("contact", id.as_str()), ("title", title), ("amount", amount), ("stage", stage), ("expected", "2027-02-10")];
        assert_eq!(s.post("/deals/add", &kit, &deal).await.status, 303, "{title}");
    }
    let columns = board().await;
    for (at, stage, count, worth, titles) in [(0, "New", 1, "15", vec!["Stickers"]), (2, "Quoted", 2, "200.3", vec!["Spring posters", "Zine run"])] {
        let column = &columns[at];
        for piece in [stage, &format!("Deals: {count}"), &format!("Worth: {worth}"), "Ada Park"].into_iter().chain(titles) {
            assert!(column.contains(piece), "{piece} in {column}");
        }
        assert!(!column.contains("None."), "{column}");
    }
    assert!(columns[1].contains("None.") && !columns[2].contains("Stickers"), "{columns:?}");
    // Ada's own page adds up hers, and has no line for a phone nobody wrote down.
    let page = s.get(&ada, &kit).await.text().split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(page.contains("Worth together: 215.3") && page.contains("Company:") && !page.contains("Phone:"), "{page}");
    s.running.stop().await;
}

#[tokio::test]
async fn my_deals_are_the_open_ones_i_have_and_a_deal_can_be_taken_over() {
    let s = crm("crm-mine").await;
    let (kit, sam) = (s.seller("kit").await, s.seller("sam").await);
    let ada = s.contact(&kit, "Ada Park").await;
    let id = s.hidden(&ada, &kit, "contact").await;
    let mut at = Vec::new();
    for (who, title, stage) in [(&kit, "Spring posters", "Quoted"), (&kit, "Zine run", "Won"), (&sam, "Stickers", "New")] {
        let deal = [("contact", id.as_str()), ("title", title), ("amount", "20"), ("stage", stage), ("expected", "2027-02-10")];
        at.push(s.post("/deals/new", who, &deal).await.header("location").expect("the deal's page").to_owned());
    }
    let mine = async |who: &str| {
        let page = s.get("/mine.html", who).await;
        s.follow_all("/mine.html", &page, who).await;
        let page = page.text();
        ["Spring posters", "Zine run", "Stickers"].into_iter().filter(|t| page.contains(t)).collect::<Vec<_>>()
    };
    // What kit won is done with, and each sees only their own.
    assert_eq!((mine(&kit).await, mine(&sam).await), (vec!["Spring posters"], vec!["Stickers"]));

    // Sam takes over the posters, from the form on the deal's page. Who asks is the session's, whatever a form says.
    let mut form = s.as_opened(&at[0], &sam).await;
    form.1.push(("owner".to_owned(), "x".repeat(43)));
    let taken = s.send(&sam, &form).await;
    assert_eq!((taken.status, taken.header("location")), (303, Some(at[0].as_str())), "{}", taken.text());
    let page = s.get(&at[0], &kit).await.text().split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(page.contains("With: sam") && page.contains("Quoted"), "{page}");
    assert_eq!((mine(&kit).await, mine(&sam).await), (vec![], vec!["Spring posters", "Stickers"]));
    s.running.stop().await;

    // A flow that answers with the list itself draws it for whoever sent the form.
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../samples/crm/crm.webcraft");
    let mut site = open(&file);
    site.backend.auth[0].kind = ProviderKind::Local { sign_up: SignUp::Open };
    let take = site.backend.flows.iter_mut().find(|f| f.id == "take_deal").and_then(|f| f.nodes.last_mut()).expect("its answer");
    take.kind = NodeKind::Respond { response: Response::Page { page: "mine".into(), values: Default::default() } };
    let s = launch("crm-mine-answer", site, &file).await;
    let kit = s.seller("kit").await;
    let ada = s.contact(&kit, "Ada Park").await;
    let id = s.hidden(&ada, &kit, "contact").await;
    let deal = [("contact", id.as_str()), ("title", "Zines"), ("amount", "20"), ("stage", "New"), ("expected", "2027-02-10")];
    let deal = s.post("/deals/new", &kit, &deal).await.header("location").expect("the deal's page").to_owned();
    let form = s.as_opened(&deal, &kit).await;
    let answer = s.send(&kit, &form).await;
    assert!(answer.status == 200 && answer.text().contains("Zines"), "{}", answer.text());
    s.running.stop().await;
}

#[test]
fn the_crms_menu_is_kept_once_and_stands_on_every_page_its_team_opens() {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../samples/crm/crm.webcraft");
    let text = std::fs::read_to_string(&file).expect("the sample");
    assert_eq!(text.matches("\"nav\"").count(), 1);
    let site = open(&file);
    let with: Vec<&str> = site.pages.iter().filter(|p| p.body[0].part.as_deref() == Some("header")).map(|p| p.slug.as_str()).collect();
    let team: Vec<&str> = site.pages.iter().filter(|p| p.access != Default::default()).map(|p| p.slug.as_str()).collect();
    assert!(with == team && with.len() == webcraft_model::places(&site, "header") && with.len() > 10, "{with:?} {team:?}");
}

#[tokio::test]
async fn a_deal_is_late_when_its_day_has_passed_and_it_is_still_open() {
    let s = crm("crm-late").await;
    let (kit, sam) = (s.seller("kit").await, s.seller("sam").await);
    let ada = s.contact(&kit, "Ada Park").await;
    let id = s.hidden(&ada, &kit, "contact").await;
    for (who, title, stage, expected) in [
        (&kit, "Posters", "Quoted", "2020-01-05"),
        (&kit, "Cards", "Won", "2020-01-05"),
        (&kit, "Zines", "New", "2099-01-05"),
        (&sam, "Stickers", "Talking", "2020-01-06"),
    ] {
        let deal = [("contact", id.as_str()), ("title", title), ("amount", "20"), ("stage", stage), ("expected", expected)];
        assert_eq!(s.post("/deals/new", who, &deal).await.status, 303, "{title}");
    }
    // What stands under the heading Late, up to the next heading of its level.
    let late = async |path: &str, who: &str| {
        let page = s.get(path, who).await.text();
        let part = page.split("<h2").find(|part| part.contains(">Late")).expect("a section").to_owned();
        ["Posters", "Cards", "Zines", "Stickers"].into_iter().filter(|t| part.contains(t)).collect::<Vec<_>>()
    };
    assert_eq!(late("/deals.html", &kit).await, ["Posters", "Stickers"], "everyone's");
    assert_eq!((late("/mine.html", &kit).await, late("/mine.html", &sam).await), (vec!["Posters"], vec!["Stickers"]));
    s.running.stop().await;
}

#[tokio::test]
async fn nobody_is_a_contact_twice() {
    let s = crm("crm-twice").await;
    let kit = s.seller("kit").await;
    let add =
        async |name: &str, email: &str| s.post("/contacts/add", &kit, &[("name", name), ("company", ""), ("email", email), ("phone", "")]).await;
    assert_eq!(add("Ada Park", "ada@example.org").await.status, 303);
    let again = add("Ada P.", "Ada@Example.org").await;
    assert!(again.status == 400 && again.text().contains("email is the same as one that is already here"), "{}", again.text());
    // Two people whose email nobody knows yet are two people.
    let bo = add("Bo Reyes", "").await.header("location").expect("a page").to_owned();
    assert_eq!(add("Cy Bell", "").await.status, 303);
    let mut form = s.as_opened(&bo.replace("/contact/", "/contact-edit/"), &kit).await;
    set(&mut form, "email", "ada@example.org");
    assert_eq!((s.send(&kit, &form).await.status, s.count("contacts").await), (400, 3));
    s.running.stop().await;
}

#[tokio::test]
async fn removing_asks_first_and_takes_what_belongs_to_the_contact_and_nothing_else() {
    let s = crm("crm-remove").await;
    let kit = s.seller("kit").await;
    let (ada, bo) = (s.contact(&kit, "Ada Park").await, s.contact(&kit, "Bo Reyes").await);
    let id = |page: &str| page.rsplit('/').next().expect("an id").to_owned();
    for (who, title) in [(&ada, "Spring posters"), (&ada, "Zine run"), (&bo, "Stickers")] {
        let (id, day) = (id(who), "2027-02-10");
        let deal = [("contact", id.as_str()), ("title", title), ("amount", "120"), ("stage", "New"), ("expected", day)];
        assert_eq!(s.post("/deals/add", &kit, &deal).await.status, 303);
        assert_eq!(s.post("/contacts/log", &kit, &[("contact", &id), ("how", "Call"), ("day", day), ("note", title)]).await.status, 303);
    }

    // One deal goes, and its contact stays. Its own page has the way to the page that asks.
    let page = s.get(&bo, &kit).await.text();
    let stickers = page.split_once("href=\"/deal/").and_then(|(_, rest)| rest.split('"').next()).expect("a deal").to_owned();
    assert!(s.get(&format!("/deal/{stickers}"), &kit).await.text().contains(&format!("href=\"/deal-remove/{stickers}\"")));
    let gone = s.send(&kit, &s.as_opened(&format!("/deal-remove/{stickers}"), &kit).await).await;
    assert_eq!((gone.status, gone.header("location")), (303, Some("/deals.html")), "{}", gone.text());
    assert_eq!((s.count("contacts").await, s.count("activities").await, s.count("deals").await), (2, 3, 2));

    // The page that asks says who, and what goes with them. Opening it removes nothing.
    let ask = format!("/contact-remove/{}", id(&ada));
    let page = s.get(&ask, &kit).await;
    s.follow_all(&ask, &page, &kit).await;
    for said in ["Ada Park", "Spring posters", "Zine run", "2027-02-10", "Nobody can bring it back"] {
        assert!(page.text().contains(said), "{said} in {}", page.text());
    }
    assert_eq!(s.count("contacts").await, 2);
    let form = s.as_opened(&ask, &kit).await;
    let gone = s.send(&kit, &form).await;
    assert_eq!((gone.status, gone.header("location")), (303, Some("/contacts.html")));
    assert_eq!(s.get("/contacts.html", &kit).await.status, 200, "and that page is there");
    assert_eq!((s.count("contacts").await, s.count("activities").await, s.count("deals").await), (1, 1, 0), "Bo's note stays");
    for page in [&ada, &ask] {
        assert_eq!(s.get(page, &kit).await.status, 404);
    }
    assert_eq!(s.send(&kit, &form).await.status, 404, "sent again, it says there is nothing there");

    // A request can go too, since a stranger's name and email are in it.
    assert_eq!(s.post("/quote", "", &[("name", "Cy"), ("email", "cy@example.org"), ("company", ""), ("message", "Cards")]).await.status, 200);
    let list = s.get("/leads.html", &kit).await.text();
    let lead = list.split_once("href=\"/request-remove/").and_then(|(_, rest)| rest.split('"').next()).expect("a link").to_owned();
    assert_eq!(s.send(&kit, &s.as_opened(&format!("/request-remove/{lead}"), &kit).await).await.header("location"), Some("/leads.html"));
    assert_eq!((s.count("leads").await, s.count("contacts").await), (0, 1));
    s.running.stop().await;
}

#[tokio::test]
async fn a_post_is_nobodys_but_the_writers_until_it_is_put_out() {
    let s = staffed("blog", "blog").await;
    let (kit, sam) = (s.staff("kit", "writer").await, s.sign_up("sam").await);
    assert_eq!((s.get("/desk.html", "").await.status, s.get("/desk.html", &sam).await.status), (303, 403));

    let mut form = s.as_opened("/desk.html", &kit).await;
    let words =
        "# What broke\n\nLine one\n\n- the *cord*\n- [a plug](https://example.org/plug), [not this](javascript:alert(1))\n\nLine \"two\" <script>";
    for (name, value) in [("title", "A <b>kettle</b>"), ("summary", "It leaked."), ("words", words)] {
        set(&mut form, name, value);
    }
    assert_eq!(s.send(&sam, &form).await.status, 403);
    let draft = s.send(&kit, &form).await.header("location").expect("the draft's page").to_owned();
    assert_eq!((s.get(&draft, "").await.status, s.get(&draft, &sam).await.status), (303, 403));
    for public in ["/", "/index.atom"] {
        let page = s.get(public, "").await;
        assert!(page.status == 200 && !page.text().contains("kettle&lt;/b"), "{public}: {}", page.text());
    }

    // What goes out is the draft as it is kept: the form holds only which one, and the day.
    let mut form = s.as_opened(&draft, &kit).await;
    assert_eq!(form.1.iter().map(|(name, _)| name.as_str()).take(2).collect::<Vec<_>>(), ["draft", "day"]);
    form.1.truncate(2);
    set(&mut form, "day", "2027-01-05");
    assert_eq!(s.send(&sam, &form).await.status, 403);
    let post = s.send(&kit, &form).await.header("location").expect("the post's page").to_owned();
    assert_eq!((s.count("posts").await, s.count("drafts").await, s.get(&draft, &kit).await.status), (1, 0, 404));
    let page = s.get(&post, "").await;
    s.follow_all(&post, &page, &kit).await;
    let read = page.text().split_whitespace().collect::<Vec<_>>().join(" ");
    let link = "<a href=\"https://example.org/plug\" rel=\"nofollow ugc\">a plug (example.org)</a>, not this";
    for shown in
        ["A &lt;b&gt;kettle&lt;/b&gt;", "<h2>What broke</h2>", "<p>Line one</p>", "the <em>cord</em>", link, "two&quot; &lt;script&gt;", "By kit"]
    {
        assert!(read.contains(shown), "{shown} in {read}");
    }
    assert!(s.get("/", "").await.text().contains(&format!("href=\"{post}\"")), "the list opens it");
    let feed = s.get("/index.atom", "").await.text();
    assert!(feed.contains(&format!("https://second-kettle.example.org{post}")) && feed.contains("It leaked."), "{feed}");

    // Changed, it keeps its address; removed, it is gone from everywhere.
    let mut form = s.as_opened(&post.replace("/post/", "/post-edit/"), &kit).await;
    assert_eq!(form.1.iter().find(|(name, _)| name == "words").expect("the words").1, words, "the marks are kept as they were typed");
    set(&mut form, "title", "Two kettles");
    assert_eq!(s.send(&kit, &form).await.header("location"), Some(post.as_str()));
    assert!(s.get("/", "").await.text().contains("Two kettles"));
    let form = s.as_opened(&post.replace("/post/", "/post-remove/"), &kit).await;
    assert_eq!((s.send("", &form).await.status, s.send(&sam, &form).await.status, s.count("posts").await), (303, 403, 1));
    assert_eq!(s.send(&kit, &form).await.header("location"), Some("/desk.html"));
    assert_eq!((s.get(&post, "").await.status, s.count("posts").await), (404, 0));
    assert!(!s.get("/index.atom", "").await.text().contains("Two kettles"));
    s.running.stop().await;
}

#[tokio::test]
async fn a_message_to_the_repair_shop_is_read_by_the_shop_and_nobody_else() {
    let s = staffed("cycles", "cycles").await;
    let sent = [("name", "Bo <i>Reyes</i>"), ("reach", "bo@example.org"), ("about", "A repair"), ("message", "The chain slips.\nCan you look?")];
    let thanks = s.post("/contact", "", &sent).await;
    assert!(thanks.status == 200 && thanks.text().contains("Your message is with us"), "{}", thanks.text());

    // A field left empty, and a choice the form doesn't offer, are refused and nothing is kept.
    for (field, value) in [("reach", ""), ("about", "A lawsuit")] {
        let spoiled: Vec<(&str, &str)> = sent.iter().map(|(n, v)| (*n, if *n == field { value } else { *v })).collect();
        let refused = s.post("/contact", "", &spoiled).await;
        assert!((400..500).contains(&refused.status), "{field}: {}", refused.status);
    }
    assert_eq!(s.count("messages").await, 1);

    assert_eq!(s.get("/messages.html", "").await.status, 303);
    let member = s.sign_up("sam").await;
    assert_eq!(s.get("/messages.html", &member).await.status, 403);
    let kit = s.staff("kit", "shop").await;
    let read = s.get("/messages.html", &kit).await.text();
    for shown in ["Bo &lt;i&gt;Reyes&lt;/i&gt;", "bo@example.org", "A repair", "The chain slips.<br>Can you look?"] {
        assert!(read.contains(shown), "{shown} in {read}");
    }
    let mail = s.only_mail();
    assert!(!mail.contains("Reyes") && !mail.contains("example.org") && !mail.contains("chain"), "{mail}");

    let ask = s.opened_from("/messages.html", &kit, "/message-remove/").await;
    assert_eq!((s.send("", &ask).await.status, s.send(&member, &ask).await.status, s.count("messages").await), (303, 403, 1));
    assert_eq!((s.send(&kit, &ask).await.header("location"), s.count("messages").await), (Some("/messages.html"), 0));
    s.running.stop().await;
}

#[tokio::test]
async fn a_night_the_crew_adds_is_on_the_list_and_the_calendar_for_anyone() {
    let s = staffed("venue", "venue-nights").await;
    let night = |title: &'static str, day: &'static str| [("title", title), ("day", day), ("doors", "8 PM"), ("price", "$10"), ("about", "")];
    let member = s.sign_up("sam").await;
    for (who, refused) in [("", 303), (member.as_str(), 403)] {
        assert_eq!(s.post("/nights", who, &night("Uninvited", "2027-03-01")).await.status, refused);
        assert_eq!(s.get("/crew.html", who).await.status, refused);
    }
    let crew = s.staff("kit", "crew").await;
    assert!(s.get("/", "").await.text().contains("Nothing is booked yet."));
    for (title, day) in [("The Moth Choir", "2099-03-05"), ("Bo Reyes", "2099-02-12"), ("Slate", "2020-02-07")] {
        assert_eq!(s.post("/nights", &crew, &night(title, day)).await.header("location"), Some("/calendar.html"), "{title}");
    }

    let list = s.get("/", "").await.text();
    let places: Vec<Option<usize>> = ["February 2099", "Bo Reyes", "March 2099", "The Moth Choir"].iter().map(|t| list.find(t)).collect();
    assert!(places.iter().all(Option::is_some) && places.is_sorted(), "by month, soonest first: {list}");
    assert!(!list.contains("Uninvited"), "{list}");
    // What has passed is on the calendar and the crew's own page, not among what's on.
    assert!(!list.contains("Slate") && !list.contains("February 2020") && !list.contains("Nothing is booked yet."), "{list}");
    assert!(s.get("/calendar.html?month=2020-02", "").await.text().contains("Slate") && s.get("/crew.html", &crew).await.text().contains("Slate"));

    let month = s.get("/calendar.html?month=2099-03", "").await.text();
    let link = month.split_once("href=\"/night/").and_then(|(_, rest)| rest.split('"').next()).expect("a link to the night");
    let page = s.get(&format!("/night/{link}"), "").await;
    assert!(page.status == 200 && page.text().contains("The Moth Choir"), "{}", page.text());
    let address = format!("/night/{link}");
    assert!(list.contains(&format!("href=\"{address}\"")), "the list opens it too: {list}");

    // Moved to another day by the crew, it keeps its address. Then it is called off.
    let mut form = s.as_opened(&format!("/night-edit/{link}"), &crew).await;
    set(&mut form, "day", "2099-04-02");
    assert_eq!((s.send("", &form).await.status, s.send(&member, &form).await.status), (303, 403));
    assert_eq!(s.send(&crew, &form).await.header("location"), Some(address.as_str()));
    assert!(s.get("/calendar.html?month=2099-04", "").await.text().contains(&address) && s.get(&address, "").await.text().contains("2099-04-02"));
    let ask = s.as_opened(&format!("/night-remove/{link}"), &crew).await;
    assert_eq!((s.send("", &ask).await.status, s.send(&member, &ask).await.status, s.count("events").await), (303, 403, 3));
    assert_eq!(
        (s.send(&crew, &ask).await.header("location"), s.get(&address, "").await.status, s.count("events").await),
        (Some("/crew.html"), 404, 2)
    );
    s.running.stop().await;
}

#[tokio::test]
async fn the_letter_keeps_an_address_once_and_only_the_crew_reads_it() {
    let s = staffed("venue", "venue-letter").await;
    let ask = [("email", "ada@example.org")];
    let (first, again) = (s.post("/letter", "", &ask).await, s.post("/letter", "", &ask).await);
    assert_eq!(first.status, 200);
    // The answer is the same, so nobody can learn from it whether an address is on the list.
    assert_eq!((again.status, again.text()), (first.status, first.text()));
    assert_eq!(s.count("letter").await, 1);
    assert!(!s.get("/", "").await.text().contains("ada@example.org"));
    let crew = s.staff("kit", "crew").await;
    assert!(s.get("/crew.html", &crew).await.text().contains("ada@example.org"));
    // Who asks to leave is taken off.
    let ask = s.opened_from("/crew.html", &crew, "/address-remove/").await;
    assert_eq!((s.send("", &ask).await.status, s.count("letter").await), (303, 1));
    assert_eq!((s.send(&crew, &ask).await.header("location"), s.count("letter").await), (Some("/crew.html"), 0));
    s.running.stop().await;
}

#[tokio::test]
async fn club_members_read_and_write_the_log_and_only_keepers_post_notices() {
    let s = staffed("club", "club").await;
    let swim = [("day", "2027-01-05"), ("water", "6.5"), ("words", "Flat calm, one seal")];
    let notice = [("title", "Steps are icy"), ("day", "2027-01-06"), ("words", "Use the ramp")];
    assert_eq!(s.get("/members.html", "").await.status, 303);
    assert_eq!(s.post("/log", "", &swim).await.status, 303);

    let sam = s.sign_up("sam").await;
    assert_eq!(s.post("/log", &sam, &swim).await.header("location"), Some("/members.html"));
    assert_eq!((s.get("/keepers.html", &sam).await.status, s.post("/notices", &sam, &notice).await.status), (403, 403));
    let kit = s.staff("kit", "keeper").await;
    assert_eq!(s.post("/notices", &kit, &notice).await.header("location"), Some("/members.html"));
    assert_eq!((s.count("log").await, s.count("notices").await), (1, 1), "what was refused is not kept");

    // The name beside a swim is the account's: the form has no field for it.
    let read = s.get("/members.html", &kit).await.text().split_whitespace().collect::<Vec<_>>().join(" ");
    for shown in ["Steps are icy", "Flat calm, one seal", "Swimmer: sam"] {
        assert!(read.contains(shown), "{shown} in {read}");
    }
    s.running.stop().await;
}

#[tokio::test]
async fn a_swim_is_changed_only_by_who_wrote_it_and_taken_out_by_a_keeper() {
    let s = staffed("club", "club-own").await;
    let (sam, ada, kit) = (s.sign_up("sam").await, s.sign_up("una").await, s.staff("kit", "keeper").await);
    for words in ["Flat calm", "One seal"] {
        assert_eq!(s.post("/log", &sam, &[("day", "2027-01-05"), ("water", "6.5"), ("words", words)]).await.status, 303);
    }
    // The links to change a swim stand beside it only for whoever wrote it, and anyone else who has the address may read the page it leads to.
    for (who, links) in [(&sam, 2), (&ada, 0), (&kit, 0)] {
        assert_eq!(s.get("/members.html", who).await.text().matches("/swim-edit/").count(), links);
    }
    // The flow asks who wrote the swim that is kept, so it is no use to send another's.
    let mut form = s.opened_from("/members.html", &sam, "/swim-edit/").await;
    set(&mut form, "words", "Two seals");
    let ask = s.opened_from("/members.html", &sam, "/swim-remove/").await;
    for who in [&ada, &kit] {
        for sent in [&form, &ask] {
            assert!(s.send(who, sent).await.text().contains("That swim isn't yours"));
        }
    }
    assert!(!s.get("/members.html", &sam).await.text().contains("Two seals") && s.count("log").await == 2);
    assert_eq!(s.send(&sam, &form).await.header("location"), Some("/members.html"));
    let read = s.get("/members.html", &ada).await.text();
    assert!(read.contains("Two seals") && read.matches("sam").count() == 2, "changed, and still sam's: {read}");
    assert_eq!((s.send(&sam, &ask).await.header("location"), s.count("log").await), (Some("/members.html"), 1));

    let strike = s.opened_from("/keepers.html", &kit, "/swim-strike/").await;
    assert_eq!((s.send(&sam, &strike).await.status, s.count("log").await), (403, 1));
    assert_eq!((s.send(&kit, &strike).await.header("location"), s.count("log").await), (Some("/keepers.html"), 0));

    let notice = [("title", "Steps are icy"), ("day", "2027-01-06"), ("words", "Use the ramp")];
    assert_eq!(s.post("/notices", &kit, &notice).await.status, 303);
    let mut form = s.opened_from("/keepers.html", &kit, "/notice-edit/").await;
    set(&mut form, "title", "Steps are clear");
    let ask = s.opened_from("/keepers.html", &kit, "/notice-remove/").await;
    assert_eq!((s.send(&sam, &form).await.status, s.send(&sam, &ask).await.status), (403, 403));
    assert_eq!(s.send(&kit, &form).await.header("location"), Some("/keepers.html"));
    assert!(s.get("/members.html", &sam).await.text().contains("Steps are clear"));
    assert_eq!((s.send(&kit, &ask).await.header("location"), s.count("notices").await), (Some("/keepers.html"), 0));
    s.running.stop().await;
}

#[tokio::test]
async fn a_tip_is_kept_locked_and_only_a_reader_fetches_it() {
    let s = staffed("tipline", "tipline").await;
    let mut photo = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_pixel(3000, 1500, image::Rgb([120, 80, 40])).write_to(&mut photo, image::ImageFormat::Jpeg).expect("writes");
    let tip = [("message", "The bridge money went to a boat"), ("contact", "wren at the ferry steps")];
    let thanks = s.post_with_photo("/tip", "", &tip, &photo.into_inner()).await;
    assert!(thanks.status == 200 && thanks.text().contains("Your tip is locked"), "{}", thanks.text());
    assert!(!s.only_mail().contains("boat"));

    assert_eq!(s.get("/desk.html", "").await.status, 303);
    let passer = s.sign_up("una").await;
    assert_eq!(s.get("/desk.html", &passer).await.status, 403);
    let reader = s.staff("kit", "reader").await;
    let desk = s.get("/desk.html", &reader).await.text();
    // The locked message is in the link itself, so only someone who may read the page has it.
    let link = desk.split_once("href=\"data:").and_then(|(_, rest)| rest.split('"').next()?.split_once(',')).expect("a link that holds the file").1;
    let locked = form_urlencoded::parse(format!("file={link}").as_bytes()).next().expect("a file").1.into_owned();
    assert!(!desk.contains("boat") && unlock(&s.key, &locked).contains("The bridge money went to a boat"), "{locked}");

    // Its photo is a file of its own, for the same people, that no browser shows and that only the key opens.
    let file =
        desk.split_once("href=\"/_webcraft/pictures/").and_then(|(_, rest)| rest.split_once("\">Sealed picture (.gpg)</a>")).expect("a link").0;
    let (at, name) = file.split_once("\" download=\"").expect("a name to save it by");
    assert!(name.starts_with("photo-") && name.ends_with(".gpg") && !desk.contains("<img"), "{file}");
    let at = format!("/_webcraft/pictures/{at}");
    let kept = s.get(&at, &reader).await;
    let header = |name| kept.header(name).unwrap_or_default();
    assert_eq!((kept.status, header("content-type"), header("content-disposition")), (200, "application/octet-stream", "attachment"));
    assert_eq!((header("cache-control"), header("x-content-type-options")), ("no-store", "nosniff"));
    let mut message = pgp::composed::Message::from_bytes(&kept.body[..]).expect("sealed").decrypt(&"".into(), &s.key).expect("opens");
    let image = image::load_from_memory(&message.as_data_vec().expect("a file")).expect("a photo");
    assert_eq!((image.width(), image.height()), (2400, 1200), "as large as the site asks");
    assert!(unlock(&s.key, &locked).contains("photo:\n    (a picture, sealed on its own)\n"));
    for cookie in ["", &passer] {
        assert_eq!(s.get(&at, cookie).await.status, 404);
    }
    assert_eq!(s.request("HEAD", &at, &[("Cookie", &passer)], b"").await.status, 404);
    // One that comes without a photo has no link to one.
    assert_eq!(s.post("/tip", "", &tip).await.status, 200);
    assert_eq!(s.get("/desk.html", &reader).await.text().matches("Sealed picture").count(), 1);
    s.send(&reader, &s.opened_from("/desk.html", &reader, "/tip-remove/").await).await;
    assert_eq!((s.count("tips").await, s.count("_pictures").await), (1, 1), "the newest went, which had none");

    let ask = s.opened_from("/desk.html", &reader, "/tip-remove/").await;
    assert_eq!((s.send("", &ask).await.status, s.send(&passer, &ask).await.status, s.count("tips").await), (303, 403, 1));
    assert_eq!((s.send(&reader, &ask).await.header("location"), s.count("tips").await), (Some("/desk.html"), 0));
    assert_eq!((s.get(&at, &reader).await.status, s.count("_pictures").await), (404, 0), "a photo goes with its tip");
    s.running.stop().await;
}

const BROKEN: [(&str, &str); 5] = [
    ("title", "Silence on 98.2"),
    ("place", "Transmitter"),
    ("since", "2027-01-05"),
    ("urgency", "Off air"),
    ("words", "Nothing since midnight. The fuse is fine."),
];

impl Server {
    /// Asks the help desk for something and gives the request's id.
    async fn ask(&self, cookie: &str, title: &str) -> String {
        let mut form = BROKEN;
        form[0].1 = title;
        let asked = self.post("/requests/ask", cookie, &form).await;
        assert_eq!(asked.status, 303, "{}", asked.text());
        asked.header("location").and_then(|l| l.strip_prefix("/request/")).expect("the request's page").to_owned()
    }

    /// What a reader sees of the page at `path`, with its spaces made one.
    async fn read(&self, path: &str, cookie: &str) -> String {
        plain(&self.get(path, cookie).await.text()).split_whitespace().collect::<Vec<_>>().join(" ")
    }
}

#[tokio::test]
async fn a_request_goes_from_nobody_to_a_fixer_to_done_and_back() {
    let s = staffed("helpdesk", "helpdesk").await;
    let (sam, kit, ada) = (s.sign_up("sam").await, s.staff("kit", "fixer").await, s.staff("una", "fixer").await);
    let id = s.ask(&sam, "Silence on 98.2").await;
    let (theirs, work) = (format!("/request/{id}"), format!("/work/{id}"));
    let asked = s.read(&theirs, &sam).await;
    for shown in ["Silence on 98.2", "New", "How bad: Off air", "Where: Transmitter", "Asked by sam", "The fuse is fine."] {
        assert!(asked.contains(shown), "{shown} in {asked}");
    }
    assert!(!asked.contains("With "), "nobody has it, so no line says who: {asked}");
    // The page's title is the request's, and its times are read by people and by machines.
    assert!(asked.contains("<title>Silence on 98.2 | Night Bus Radio help desk</title>"), "{asked}");
    assert!(asked.contains("Broken since <time datetime=\"2027-01-05\">January 5, 2027</time>"), "{asked}");
    let (_, on) = asked.split_once("Asked on <time datetime=\"").expect("when it was asked");
    let stamp = on.split('"').next().and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok()).expect("a moment");
    assert!((chrono::Utc::now() - stamp.to_utc()).num_seconds().abs() < 60, "now, by the server's clock: {stamp}");

    // Where the desk lists it, as the lists that hold it, and what the page says of who has it.
    let desk = async |who: &str| {
        let read = s.read("/desk.html", who).await;
        let (_, lists) = read.split_once("Yours").expect("the lists");
        let (mine, rest) = lists.split_once("Nobody has these").expect("the queue");
        let (queue, all) = rest.split_once("What everyone has").expect("everyone's");
        [mine, queue, all].map(|part| part.contains("Silence on 98.2"))
    };
    let one = [("request", id.as_str())];
    let press = async |who: &str, to: &str| {
        let moved = s.post(to, who, &one).await;
        assert_eq!((moved.status, moved.header("location")), (303, Some(work.as_str())), "{to}: {}", moved.text());
        s.read(&theirs, &sam).await
    };
    assert_eq!(desk(&kit).await, [false, true, false]);
    let taken = press(&kit, "/work/take").await;
    assert!(taken.contains("Being fixed") && taken.contains("With kit"), "{taken}");
    assert_eq!((desk(&kit).await, desk(&ada).await), ([true, false, true], [false, false, true]));

    // Ada can be given it once she is on the list, and she is on it once.
    assert_eq!(s.post("/fixers/join", &ada, &[]).await.header("location"), Some("/fixers.html"));
    assert_eq!((s.post("/fixers/join", &ada, &[]).await.status, s.count("fixers").await), (400, 1));
    let form = s.get(&work, &kit).await.text();
    let choice = form.split("<option value=\"").find_map(|o| o.split_once('"').filter(|(_, rest)| rest.starts_with(">una"))).expect("una");
    let given = s.post("/work/hand", &kit, &[("request", &id), ("fixer", choice.0)]).await;
    assert_eq!(given.header("location"), Some(work.as_str()), "{}", given.text());
    assert!(s.read(&theirs, &sam).await.contains("With una"));
    assert_eq!((desk(&kit).await, desk(&ada).await), ([false, false, true], [true, false, true]));

    assert!(press(&ada, "/work/wait").await.contains("Waiting"));
    assert_eq!(desk(&ada).await, [true, false, true]);
    // Put back, it is nobody's: the page doesn't say otherwise and no list of anyone's has it.
    let back = press(&ada, "/work/back").await;
    assert!(back.contains("New") && !back.contains("With "), "{back}");
    assert_eq!((desk(&ada).await, desk(&kit).await), ([false, true, false], [false, true, false]));

    assert!(press(&kit, "/work/finish").await.contains("Done"));
    assert_eq!(desk(&kit).await, [false; 3]);
    assert!(s.read("/done.html", &kit).await.contains("How many so far: 1") && !s.read("/broken.html", &sam).await.contains("Silence"));

    // Whether it works is for whoever asked to say. A fixer who asked for nothing is refused as well.
    for path in ["/requests/broken", "/requests/works"] {
        assert!(plain(&s.post(path, &kit, &one).await.text()).contains("You didn't ask for that one"), "{path}");
    }
    assert!(s.read(&theirs, &sam).await.contains("Done"), "what was refused changed nothing");
    assert_eq!(s.post("/requests/broken", &sam, &one).await.header("location"), Some(theirs.as_str()));
    let again = s.read(&theirs, &sam).await;
    assert!(again.contains("New") && !again.contains("With "), "{again}");
    assert_eq!(desk(&kit).await, [false, true, false]);
    assert_eq!(s.post("/requests/works", &sam, &one).await.status, 303);
    assert!(s.read(&theirs, &sam).await.contains("Done"));
    s.running.stop().await;
}

#[tokio::test]
async fn only_fixers_work_on_requests_and_read_their_notes() {
    let s = staffed("helpdesk", "helpdesk-doors").await;
    let (sam, kim, kit) = (s.sign_up("sam").await, s.sign_up("kim").await, s.staff("kit", "fixer").await);
    let id = s.ask(&sam, "Silence on 98.2").await;
    s.ask(&kim, "A squeaky chair").await;
    // Each has their own list, and everyone sees all that is broken.
    let mine = s.read("/help.html", &sam).await;
    assert!(mine.contains("Silence") && !mine.contains("squeaky"), "{mine}");
    let all = s.read("/broken.html", &sam).await;
    assert!(all.contains("Silence") && all.contains("squeaky"), "{all}");

    // In the menu, the link of the page that is open says so, at whatever address the page is.
    for (path, words) in [("/", "Night Bus Radio help desk"), ("/index.html", "Night Bus Radio help desk"), ("/broken.html", "What is broken")] {
        let page = s.read(path, &sam).await;
        let marked: Vec<&str> = page.split("aria-current=\"page\">").skip(1).filter_map(|rest| rest.split("</a>").next()).map(str::trim).collect();
        assert_eq!(marked, [words], "{path}");
    }
    assert!(!s.read(&format!("/request/{id}"), &sam).await.contains("aria-current"), "no link leads to where it is");

    let words = [("request", id.as_str()), ("words", "Look behind the rack")];
    assert_eq!(s.post("/requests/say", &sam, &words).await.header("location"), Some(format!("/request/{id}").as_str()));
    assert_eq!(s.post("/work/answer", &kit, &words).await.header("location"), Some(format!("/work/{id}").as_str()));
    // Nobody says when they wrote: a form that tries is taken without it.
    let old = [words[0], ("words", "Backdated"), ("at", "2001-01-01T00:00:00Z"), ("time.now", "2001-01-01T00:00:00Z")];
    let backdated = s.post("/requests/say", &sam, &old).await.status;
    assert!(backdated == 303 || backdated == 400, "{backdated}");
    assert!(!s.read(&format!("/request/{id}"), &sam).await.contains("2001"));
    let note = [("request", id.as_str()), ("words", "The spare is in the blue box")];
    assert_eq!(s.post("/work/note", &kit, &note).await.status, 303);
    assert_eq!(s.post("/fixers/join", &kit, &[]).await.status, 303);
    let read = s.read(&format!("/request/{id}"), &sam).await;
    assert!(read.matches("Look behind the rack").count() == 2 && !read.contains("blue box"), "{read}");
    assert!(s.read(&format!("/work/{id}"), &kit).await.contains("blue box"));

    // Every page and flow of the desk, for someone who has only an account, and for a stranger.
    let site = open(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../samples/helpdesk/helpdesk.webcraft"));
    let fixers = Access::Role { name: "fixer".into() };
    let paths = site.pages.iter().filter(|p| p.access == fixers);
    let mut shut = 0;
    for page in paths {
        let path = if page.item.is_some() { format!("/{}/{id}", page.slug) } else { format!("/{}.html", page.slug) };
        assert_eq!((s.get(&path, &sam).await.status, s.get(&path, "").await.status), (403, 303), "{path}");
        shut += 1;
    }
    for path in ["take", "wait", "finish", "back", "hand", "answer", "note", "remove"].map(|p| format!("/work/{p}")) {
        assert_eq!((s.post(&path, &sam, &note).await.status, s.post(&path, "", &note).await.status), (403, 303), "{path}");
    }
    for path in ["/fixers/join", "/fixers/leave"] {
        assert_eq!((s.post(path, &sam, &[]).await.status, s.post(path, "", &[]).await.status), (403, 303), "{path}");
    }
    for path in ["/requests/ask", "/requests/say", "/requests/works", "/requests/broken"] {
        assert_eq!(s.post(path, "", &note).await.status, 303, "{path}");
    }
    let flows = site.backend.flows.iter().filter(|f| f.access == fixers).count();
    assert_eq!((shut, flows), (6, 10), "a page or flow was added: try it here too");
    assert!(s.read(&format!("/request/{id}"), &sam).await.contains("New"), "what was refused changed nothing");

    // Removing takes what belongs to the request, and nothing else.
    let sent = s.post("/work/remove", &kit, &[("request", &id)]).await;
    assert_eq!(sent.header("location"), Some("/desk.html"), "{}", sent.text());
    assert_eq!((s.count("requests").await, s.count("replies").await, s.count("notes").await, s.count("fixers").await), (1, 0, 0, 1));
    let leave = s.opened_from("/fixers.html", &kit, "/off/").await;
    assert_eq!((s.send(&kit, &leave).await.header("location"), s.count("fixers").await), (Some("/fixers.html"), 0));
    s.running.stop().await;
}

const KEEP: [(&str, &str); 3] = [("name", "Repairs"), ("about", "Mending what others throw out"), ("rules", "")];

impl Server {
    /// Makes a board as the moderator `cookie` is, and gives its id.
    async fn board(&self, cookie: &str) -> String {
        assert_eq!(self.post("/desk/boards/add", cookie, &KEEP).await.header("location"), Some("/boards.html"));
        let front = self.read("/", "").await;
        front.split_once("href=\"/board/").and_then(|(_, rest)| rest.split('"').next()).expect("its link").to_owned()
    }

    /// What is read on the page that a form leads to once it is sent.
    async fn sent(&self, path: &str, cookie: &str, form: &[(&str, &str)]) -> String {
        let reply = self.post(path, cookie, form).await;
        match reply.header("location") {
            Some(to) => self.read(to, cookie).await,
            None => plain(&reply.text()),
        }
    }

    /// The first id that a page at `path` links to under `start`.
    async fn first(&self, path: &str, cookie: &str, start: &str) -> String {
        let page = self.read(path, cookie).await;
        let id = page.split_once(&format!("href=\"{start}")).and_then(|(_, rest)| rest.split('"').next());
        id.unwrap_or_else(|| panic!("no {start} in {page}")).to_owned()
    }

    async fn thread(&self, cookie: &str, board: &str, title: &str, words: &str) -> String {
        let started = self.sent("/threads/start", cookie, &[("board", board), ("title", title), ("words", words)]).await;
        assert!(started.contains(title), "{started}");
        self.first("/mine.html", cookie, "/thread/").await
    }
}

#[tokio::test]
async fn a_thread_is_answered_found_and_marked_useful_once_by_each() {
    let s = staffed("forum", "forum").await;
    let (sam, kit, ada) = (s.sign_up("sam").await, s.staff("kit", "moderator").await, s.sign_up("una").await);
    let board = s.board(&kit).await;
    let lamp = s.thread(&sam, &board, "A lamp that hums", "It hums at night.").await;
    s.thread(&ada, &board, "Glue for brass", "Which glue holds?").await;

    // Anyone reads it, and writing asks them to sign in and brings them back to where they were.
    let page = format!("/thread/{lamp}");
    assert!(s.read(&page, "").await.contains("By sam"));
    let door = s.get(&format!("/answer/{lamp}"), "").await;
    assert!(door.status == 303 && door.header("location").is_some_and(|to| to.contains(&lamp)), "{:?}", door.header("location"));

    let answer = async |who: &str, words: &str| s.sent("/threads/answer", who, &[("thread", &lamp), ("words", words)]).await;
    assert!(!answer("", "Nobody").await.contains("Nobody") && s.count("answers").await == 0);
    // The clock tells seconds, so what is said now is after what was said in this one.
    tokio::time::sleep(std::time::Duration::from_secs(1)).await;
    for (who, words) in [(&ada, "Is it the ballast?"), (&sam, "It is the ballast.")] {
        assert!(answer(who, words).await.contains(words));
    }
    let read = s.read(&page, "").await;
    let (first, last) = (read.find("Is it the ballast?").expect("the first"), read.find("It is the ballast.").expect("the last"));
    assert!(first < last, "oldest first: {read}");

    // The one answered last comes first, with how many answers it has; one that a moderator pins goes above them, and says so in the log.
    let shown = async |path: &str| {
        let read = s.read(path, "").await;
        (read.find("A lamp that hums").expect("the lamp"), read.find("Glue for brass").expect("the glue"), read)
    };
    let (lamp_at, glue_at, front) = shown("/").await;
    assert!(lamp_at < glue_at && front.contains("Answers: 2") && front.contains("Answers: 0"), "{front}");
    let glue = s.first("/mine.html", &ada, "/thread/").await;
    let pin = [("thread", glue.as_str()), ("why", "Everyone asks this")];
    assert_eq!((s.post("/desk/pin", &sam, &pin).await.status, s.post("/desk/pin", &kit, &pin).await.status), (403, 303));
    let (lamp_at, glue_at, read) = shown(&format!("/board/{board}")).await;
    assert!(glue_at < lamp_at && read.matches("Glue for brass").count() == 1, "{read}");
    assert!(s.read("/log.html", "").await.contains("Why: Everyone asks this"));

    // Each person counts once, however often they say it.
    for who in [&ada, &ada, &kit, &ada] {
        assert_eq!(s.post("/threads/useful", who, &[("thread", &lamp)]).await.status, 303);
    }
    assert_eq!(s.count("marks").await, 2);
    let (lamp_at, glue_at, read) = shown("/useful.html").await;
    assert!(lamp_at < glue_at && read.contains("Found useful by: 2"), "{read}");

    let found = s.read("/find.html?find=hums", "").await;
    assert!(found.contains("A lamp that hums") && !found.contains("Glue for brass"), "{found}");
    s.running.stop().await;
}

#[tokio::test]
async fn what_someone_wrote_is_taken_back_by_them_alone_and_leaves_no_words_or_name() {
    let s = staffed("forum", "forum-own").await;
    let (sam, kit, ada) = (s.sign_up("sam").await, s.staff("kit", "moderator").await, s.sign_up("una").await);
    let board = s.board(&kit).await;
    let thread = s.thread(&sam, &board, "A lamp that hums", "I live by the old mill.").await;
    assert_eq!(s.post("/threads/answer", &ada, &[("thread", &thread), ("words", "So do I.")]).await.status, 303);
    let answer = s.first("/mine.html", &ada, "/one/").await;

    for who in [&sam, &kit] {
        assert!(s.sent("/answers/take-back", who, &[("answer", &answer)]).await.contains("That isn't yours"));
    }
    assert!(s.sent("/threads/take-back", &ada, &[("thread", &thread)]).await.contains("That isn't yours"));
    assert!(s.read(&format!("/thread/{thread}"), "").await.contains("So do I."));

    assert_eq!(s.post("/answers/take-back", &ada, &[("answer", &answer)]).await.status, 303);
    assert_eq!(s.post("/threads/take-back", &sam, &[("thread", &thread)]).await.status, 303);
    let left = s.read(&format!("/thread/{thread}"), &kit).await;
    assert_eq!(left.matches("Taken back by the person who wrote it.").count(), 2, "{left}");
    for gone in ["hums", "old mill", "So do I", "sam", "una"] {
        assert!(!left.contains(gone), "{gone} in {left}");
    }
    // It is in no list, not even a moderator's, and takes no more answers. Taking back what nobody wrote does nothing.
    assert!(!s.read("/", "").await.contains("/thread/") && !s.read("/desk.html", &kit).await.contains(&thread));
    assert!(s.sent("/threads/answer", &ada, &[("thread", &thread), ("words", "Hello?")]).await.contains("That thread is closed"));
    assert!(s.sent("/threads/take-back", &sam, &[("thread", &thread)]).await.contains("That isn't yours"));
    s.running.stop().await;
}

#[tokio::test]
async fn a_report_names_no_one_and_what_a_moderator_does_is_there_for_anyone_to_read() {
    let s = staffed("forum", "forum-desk").await;
    let (sam, kit, ada) = (s.sign_up("sam").await, s.staff("kit", "moderator").await, s.sign_up("una").await);
    let board = s.board(&kit).await;
    let thread = s.thread(&sam, &board, "Lamps for sale", "Ten each.").await;
    assert_eq!(s.post("/threads/answer", &sam, &[("thread", &thread), ("words", "Nine, then.")]).await.status, 303);
    let answer = s.first("/mine.html", &sam, "/one/").await;

    let why = [("kind", "Selling something"), ("more", "Look at the price")];
    let thanks = s.post("/threads/report", &ada, &[("thread", &thread), why[0], why[1]]).await;
    assert!(thanks.text().contains("Thank you"), "{}", thanks.text());
    assert_eq!(s.post("/answers/report", &ada, &[("answer", &answer), why[0], why[1]]).await.status, 200);
    assert_eq!((s.get("/desk.html", &ada).await.status, s.get("/desk.html", "").await.status), (403, 303));
    let desk = s.read("/desk.html", &kit).await;
    assert!(desk.matches("Look at the price").count() == 2 && !desk.contains("una"), "{desk}");
    // The second says which answer it is about.
    let reports: Vec<&str> = desk.split("href=\"/report/").skip(1).filter_map(|r| r.split('"').next()).collect();
    assert!(!s.read(&format!("/report/{}", reports[0]), &kit).await.contains("Nine, then."));
    assert!(s.read(&format!("/report/{}", reports[1]), &kit).await.contains("Nine, then."));

    // Closed, stopped, then removed: each with a reason, none by anyone but a moderator.
    let because = ("why", "Nothing is sold here");
    let acts = [
        ("/desk/lock", "thread", &thread),
        ("/desk/ban-thread", "thread", &thread),
        ("/desk/remove-answer", "answer", &answer),
        ("/desk/remove-thread", "thread", &thread),
    ];
    for (path, key, id) in acts {
        assert_eq!(s.post(path, &sam, &[(key, id), because]).await.status, 403, "{path}");
        assert_eq!(s.post(path, &kit, &[(key, id), ("why", " ")]).await.status, 400, "{path} with no reason");
        assert_eq!(s.count("log").await, acts.iter().position(|(p, ..)| *p == path).expect("one of them") as i64);
        assert!(s.post(path, &kit, &[(key, id), because]).await.status == 303, "{path}");
        if path == "/desk/lock" {
            assert!(s.sent("/threads/answer", &ada, &[("thread", &thread), ("words", "Me!")]).await.contains("That thread is closed"));
        }
    }
    let left = s.read(&format!("/thread/{thread}"), "").await;
    assert!(
        left.matches("Removed by a moderator: Nothing is sold here").count() == 2 && !left.contains("Ten each") && !left.contains("sam"),
        "{left}"
    );
    let log = s.read("/log.html", "").await;
    for shown in ["Closed a thread", "Stopped someone from writing", "Removed an answer", "Removed a thread", "By kit"] {
        assert!(log.contains(shown), "{shown} in {log}");
    }
    assert!(!log.contains("sam"), "it names who acted, never whose words they were: {log}");

    // Whoever was stopped can't write until they are let back in, and nothing they send is kept.
    let try_again = [("board", board.as_str()), ("title", "Lamps again"), ("words", "Eight?")];
    assert!(s.sent("/threads/start", &sam, &try_again).await.contains("You can't write here for now"));
    assert_eq!(s.count("threads").await, 1);
    let ban = s.first("/bans.html", &kit, "/ban/").await;
    let lifted = s.post("/desk/lift", &kit, &[("ban", &ban), ("why", "Sorted out")]).await;
    assert_eq!((lifted.header("location"), s.count("bans").await), (Some("/bans.html"), 0));
    s.thread(&sam, &board, "Lamps, given away", "Free to a good home.").await;

    assert_eq!(s.post("/desk/close", &kit, &[("report", reports[0])]).await.header("location"), Some("/desk.html"));
    assert_eq!(s.count("reports").await, 1);
    s.running.stop().await;
}

#[tokio::test]
async fn the_search_finds_pages_of_the_sites_its_keepers_picked_and_forgets_one_that_is_left_out() {
    let s = staffed("finder", "finder").await;
    let (sam, kit) = (s.sign_up("sam").await, s.staff("kit", "keeper").await);
    // Anyone can ask, without saying who they are, and only a keeper reads it or adds a site.
    let ask = [("kind", "Look in this site"), ("address", "https://lamps.example.org/"), ("words", "It is good")];
    assert!(s.sent("/ask", "", &ask).await.contains("Thank you"));
    assert_eq!((s.get("/desk.html", "").await.status, s.get("/desk.html", &sam).await.status), (303, 403));
    let lamps = [("name", "Lamps"), ("address", "https://lamps.example.org/"), ("about", "Mending them"), ("listed", "on")];
    let later = [("name", "Later"), ("address", "https://later.example.org/"), ("about", "Not yet")];
    assert_eq!((s.post("/desk/add", "", &lamps).await.status, s.post("/desk/add", &sam, &lamps).await.status), (303, 403));
    for site in [&lamps[..], &later[..]] {
        assert_eq!(s.post("/desk/add", &kit, site).await.header("location"), Some("/desk.html"));
    }
    assert!(s.post("/desk/add", &kit, &lamps).await.status == 400, "no site is on the list twice");
    let public = s.read("/sites.html", "").await;
    assert!(public.contains("Lamps") && !public.contains("Later"), "{public}");

    // The pages, as `webcraft-cli gather` keeps them.
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../samples/finder/finder.webcraft");
    let (site, data) = (open(&file), s.data.clone());
    let list = tokio::task::spawn_blocking(move || {
        let all = webcraft_serve::gathered::sites(&site, &data, "pages").expect("lists");
        let page = |address, title, words| webcraft_serve::gathered::Page { address, title, opening: words, words };
        let found = [
            page("https://lamps.example.org/hum", "Why it hums", "An old ballast hums."),
            page("https://lamps.example.org/ballast", "Ballast", "How to change it."),
        ];
        webcraft_serve::gathered::keep(&site, &data, "pages", &all[0].0, &found, true, "2027-01-05T10:00:00Z").expect("keeps");
        all.into_iter().map(|(_, address, listed)| (address, listed)).collect::<Vec<_>>()
    });
    assert_eq!(list.await.expect("joins"), [("https://lamps.example.org/".to_owned(), true), ("https://later.example.org/".to_owned(), false)]);

    let read = s.read("/?find=ballast", "").await;
    let at = |words: &str| read.find(words).unwrap_or_else(|| panic!("{words} in {read}"));
    assert!(at("href=\"https://lamps.example.org/ballast\"") < at("href=\"https://lamps.example.org/hum\""), "the title counts for more");
    assert!(read.contains("Pages found: 2") && read.contains("From Lamps"), "{read}");
    assert!(s.read("/?find=candle", "").await.contains("Nothing here has all of that"));

    // Left out: its pages go at once, and it stays on the keepers' list, so that it isn't added again.
    let id = s.first("/sites.html", "", "/site/").await;
    assert_eq!(s.post("/desk/leave", &sam, &[("site", &id)]).await.status, 403);
    assert_eq!(s.post("/desk/leave", &kit, &[("site", &id)]).await.header("location"), Some("/desk.html"));
    assert_eq!((s.count("pages").await, s.count("sites").await), (0, 2));
    assert!(s.read("/sites.html", "").await.contains("Nowhere yet.") && s.read("/desk.html", &kit).await.contains("Lamps"));
    s.running.stop().await;
}

/// A key as WireGuard writes one: 32 bytes, here all alike.
fn wireguard_key(of: u8) -> String {
    use base64::Engine as _;
    base64::engine::general_purpose::STANDARD.encode([of; 32])
}

#[tokio::test]
async fn a_device_gets_an_address_of_its_own_until_it_is_taken_off() {
    let s = staffed("tunnel", "tunnel").await;
    let (sam, ada, kit) = (s.sign_up("sam").await, s.sign_up("una").await, s.staff("kit", "operator").await);
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../samples/tunnel/tunnel.webcraft");
    let rows = async |import: Option<String>| {
        let (site, data) = (open(&file), s.data.clone());
        let moved = tokio::task::spawn_blocking(move || match import {
            Some(text) => webcraft_serve::rows::import(&site, &data, "seats", &text, false, false).map(|done| done.added.to_string()),
            None => webcraft_serve::rows::export(&site, &data, "devices"),
        });
        moved.await.expect("joins").expect("moves")
    };
    let add = async |who: &str, name: &str, key: u8| s.sent("/devices/add", who, &[("name", name), ("key", &wireguard_key(key))]).await;
    assert!(add(&sam, "Phone", 1).await.contains("There is no room just now") && s.count("devices").await == 0);
    let seats: String = (2..9).map(|n| format!("10.66.0.{n},no\n")).collect();
    assert_eq!(rows(Some(format!("address,taken\n{seats}"))).await, "7");

    for n in 1..=5 {
        let mine = add(&sam, &format!("Device {n}"), n).await;
        assert!(mine.contains(&format!("Address = 10.66.0.{}", n + 1)) && mine.contains(&format!("Devices so far: {n}")), "{mine}");
    }
    assert!(add(&sam, "Sixth", 6).await.contains("You have 5 devices"), "as many as one person may have");
    // Two devices with one key would be one device to WireGuard, whoever they are. A refusal takes no address.
    assert!(add(&ada, "Copy", 1).await.contains("same as one"), "{}", add(&ada, "Copy", 1).await);
    let hers = add(&ada, "Laptop", 7).await;
    assert!(hers.contains("Address = 10.66.0.7") && !hers.contains("Device 1"), "only her own: {hers}");

    // Taken off by its owner alone, and its address goes round again.
    let id = s.first("/devices.html", &sam, "/device/").await;
    assert!(s.sent("/devices/drop", &ada, &[("device", &id)]).await.contains("That isn't your device") && s.count("devices").await == 6);
    assert!(!s.sent("/devices/drop", &sam, &[("device", &id)]).await.contains("10.66.0.2"));
    assert!(s.read("/desk.html", &kit).await.contains("Devices: 5") && s.read("/desk.html", &kit).await.contains("Addresses left: 2"));
    assert_eq!((s.get("/desk.html", &sam).await.status, s.get("/devices.html", "").await.status), (403, 303));

    // A key that cannot be a WireGuard key is refused by the form, and takes no address.
    let refused = s.sent("/devices/add", &sam, &[("name", "Sly"), ("key", "x= PostUp = sh")]).await;
    assert!(refused.contains("key must hold only digits, the letters a to z, and + / ="), "{refused}");
    let short = s.sent("/devices/add", &sam, &[("name", "Sly"), ("key", "abc")]).await;
    assert!(short.contains("key must be at least 44 characters long"), "{short}");
    assert_eq!(s.count("devices").await, 5);
    // What the operator gives the servers: every device that has a key, and nothing of what isn't one.
    // 44 letters pass the form but are not a key, so the script still leaves that device out.
    assert_eq!(s.post("/devices/add", &sam, &[("name", "Sly"), ("key", &"A".repeat(44))]).await.header("location"), Some("/devices.html"));
    let csv = rows(None).await;
    let script = file.with_file_name("peers.py");
    let (peers, left_out) = tokio::task::spawn_blocking(move || {
        use std::io::Write as _;
        use std::process::{Command, Stdio};
        let mut run =
            Command::new("python3").arg(script).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().expect("python3");
        run.stdin.take().expect("open").write_all(csv.as_bytes()).expect("writes");
        let out = run.wait_with_output().expect("ends");
        (String::from_utf8(out.stdout).expect("UTF-8"), String::from_utf8(out.stderr).expect("UTF-8"))
    })
    .await
    .expect("joins");
    assert_eq!(peers.matches("[Peer]").count(), 5, "{peers}");
    assert!(peers.contains(&format!("PublicKey = {}\nAllowedIPs = 10.66.0.7/32\n", wireguard_key(7))) && !peers.contains("PostUp"), "{peers}");
    assert!(left_out.starts_with("left out: the device in row ") && left_out.lines().count() == 1, "{left_out}");

    // Servers are the operator's, and anyone can read them.
    let server =
        [("place", "Reykjavik, Iceland"), ("state", "Open"), ("endpoint", "is.example.org:51820"), ("key", &wireguard_key(9)), ("about", "")];
    assert_eq!((s.post("/desk/servers/add", &sam, &server).await.status, s.post("/desk/servers/add", &kit, &server).await.status), (403, 303));
    let read = s.read("/servers.html", "").await;
    assert!(read.contains("Endpoint = is.example.org:51820") && read.contains("AllowedIPs = 0.0.0.0/0, ::/0"), "{read}");
    s.running.stop().await;
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "needs Monero's own programs on this computer: see monero.rs"]
async fn three_wallets_make_pay_and_settle_an_order_through_the_site() {
    an_order_with_wallets("escrow", true).await;
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "needs Monero's own programs on this computer: see monero.rs"]
async fn a_buyer_gets_the_money_back_from_a_seller_who_is_never_heard_from_again() {
    an_order_with_wallets("escrow-back", false).await;
}

/// A whole order on the market with three real wallets. Every message goes by the site, as people would pass it, and is read back from the
/// order's page.
#[cfg(unix)]
async fn an_order_with_wallets(name: &str, seller_is_there: bool) {
    use common::monero::{Chain, Wallet, XMR};
    use serde_json::json;

    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../samples/market/market.webcraft");
    // A private chain writes its addresses as the real one does, so this copy of the market takes those and not the test network's.
    let own = std::fs::read_to_string(&file).expect("the market").replace("\"5\"", "\"4\"");
    let mut site = from_json(&own).expect("still a site");
    site.backend.auth[0].kind = ProviderKind::Local { sign_up: SignUp::Open };
    let s = launch(name, site, &file).await;
    let (sam, bo) = (s.sign_up("sam").await, s.sign_up("bobby").await);
    let mia = s.staff("mia", "mediator").await;
    let chain = Chain::new(name);
    let usual = [chain.wallet(), chain.wallet(), chain.wallet()];
    let shop = [("name", "Spoon Bench"), ("about", "Spoons."), ("sends", "Anywhere"), ("signs", &usual[1].address())];
    s.sent("/shops/open", &sam, &shop).await;
    let thing = [("title", "Oak spoon"), ("kind", "Made by hand"), ("words", "Oiled."), ("price", "1000"), ("stock", "2")];
    s.sent("/things/add", &sam, &thing).await;
    let id = s.first("/", "", "/thing/").await;
    let who = [(&bo, "buyer", "The buyer"), (&sam, "seller", "The seller"), (&mia, "mediator", "The mediator")];

    let path = s.post("/orders/ask", &bo, &[("thing", &id), ("address", "7 Quay Street")]).await.header("location").expect("one").to_owned();
    let order = path.trim_start_matches("/order/").to_owned();
    let act = async |by: usize, flow: &str, more: &[(&str, &str)]| {
        let form: Vec<(&str, &str)> = [("order", order.as_str())].into_iter().chain(more.iter().copied()).collect();
        s.sent(&format!("/{flow}"), who[by].0, &form).await
    };
    // What the page `page` shows under this person's name in the list it stands in, the first one.
    let said = |page: &str, by: usize| {
        let start = format!(">{}</p>", who[by].2);
        let after = page.split_once(&start).unwrap_or_else(|| panic!("nothing from {}: {page}", who[by].2)).1;
        let longest = after.split_once("</article>").expect("a card").0.split(['<', '>']).max_by_key(|t| t.len());
        longest.expect("words").trim().to_owned()
    };
    act(1, "orders/agree", &[]).await;
    act(2, "disputes/stand", &[("signs", &usual[2].address()), ("printed", "On my own page")]).await;

    // The wallets, through the four steps.
    let new = [chain.wallet(), chain.wallet(), chain.wallet()];
    for step in 1..=4 {
        let page = s.read(&path, &bo).await;
        for (i, wallet) in new.iter().enumerate() {
            let theirs = || (0..3).filter(|j| *j != i).map(|j| said(&page, j)).collect::<Vec<_>>();
            let mine = match step {
                1 => wallet.text("prepare_multisig", json!({"enable_multisig_experimental": true}), "multisig_info"),
                2 => wallet.text("make_multisig", json!({"multisig_info": theirs(), "threshold": 2, "password": "p"}), "multisig_info"),
                _ => wallet.text("exchange_multisig_keys", json!({"multisig_info": theirs(), "password": "p"}), "multisig_info"),
            };
            if step < 4 {
                if step == 2 {
                    let early =
                        act(i, &format!("orders/finished-{}", who[i].1), &[("wallet", &wallet.address()), ("proof", "x"), ("signature", "x")]).await;
                    assert!(early.contains("wallet must not have 1111111111 in it"), "the address before the wallet is finished");
                }
                act(i, &format!("orders/letter-{}", who[i].1), &[("words", &mine)]).await;
                assert!(wallet.ask("export_multisig_info", json!({})).is_err(), "nothing to prove it with before it is finished");
            }
        }
    }
    // Each opens the copy they keep, and goes on with that one.
    let wallets = new.each_ref().map(|w| chain.copy_of(w));
    drop(new);
    for (i, wallet) in wallets.iter().enumerate() {
        let address = wallet.address();
        let signature = usual[i].text("sign", json!({"data": address}), "signature");
        let proof = wallet.text("export_multisig_info", json!({}), "info");
        act(i, &format!("orders/finished-{}", who[i].1), &[("wallet", &address), ("proof", &proof), ("signature", &signature)]).await;
    }

    // The buyer takes the address from the page, checks both signatures there, and pays.
    let page = s.read(&path, &bo).await;
    let shown = |label: &str| page.split_once(label).expect("shown").1.split('<').next().expect("words").trim().to_owned();
    let to = shown("To this address: ");
    for (i, signature) in [(1, shown("The seller's signature: ")), (2, shown("The mediator's signature on that address: "))] {
        let asked = json!({"data": to, "address": usual[i].address(), "signature": signature});
        assert_eq!(usual[0].ask("verify", asked).expect("read")["good"], true);
        assert!(page.contains(&usual[i].address()));
    }
    chain.pay(&to, XMR, 0);
    act(0, "orders/i-paid", &[("words", &"0".repeat(64))]).await;

    // Whoever signs, and whose money it is in the end.
    let (one, other, paid) = if seller_is_there { (0, 1, 1) } else { (2, 0, 0) };
    if seller_is_there {
        assert_eq!(wallets[1].holds(), XMR);
        act(1, "orders/came-in", &[]).await;
        act(1, "orders/sent", &[]).await;
        assert!(act(0, "orders/arrived", &[]).await.contains("Arrived"));
    } else {
        act(0, "orders/say-wrong", &[("words", "Not a word from them.")]).await;
        let decided = [("decision", "The buyer gets it all back"), ("words", "Nothing was sent.")];
        assert!(act(2, "disputes/settle", &decided).await.contains("Settled"));
    }
    let leave = async |by: usize, what: &str, words: &str| {
        let left = act(by, &format!("orders/box-{}", who[by].1), &[("what", what), ("words", words)]).await;
        assert!(left.contains(words), "{left}");
    };
    let export = |w: &Wallet| {
        w.holds();
        w.text("export_multisig_info", json!({}), "info")
    };
    for i in [one, other] {
        leave(i, "What my wallet exported", &export(&wallets[i])).await;
    }
    let page = s.read(&path, &bo).await;
    let parcels = page.split_once("Sign the payment out").expect("the box").1;
    wallets[one].ask("import_multisig_info", json!({"info": [said(parcels, other)]})).expect("read");
    wallets[other].ask("import_multisig_info", json!({"info": [said(parcels, one)]})).expect("read");
    let mine = chain.wallet();
    leave(one, "A payment for the other one to sign", &wallets[one].propose(&mine.address()).expect("a payment")).await;
    let page = s.read(&path, who[other].0).await;
    let payment = said(page.split_once("Sign the payment out").expect("the box").1, one);
    let what = wallets[other].ask("describe_transfer", json!({"multisig_txset": payment})).expect("read");
    assert_eq!(what["desc"][0]["recipients"][0]["address"], mine.address(), "what the other one looks at before signing");
    wallets[other].send(&wallets[other].sign(&payment).expect("signed")).expect("sent");
    chain.mine(10);
    assert!(mine.holds() > XMR / 100 * 99, "all of it but the network's fee");
    let done = act(paid, &format!("orders/{}-has-it", who[paid].1), &[]).await;
    assert!(done.contains("Done") && !done.contains("Quay Street"), "{done}");
    s.running.stop().await;
}

/// An address as a wallet on Monero's test network shows it, all of one letter.
fn test_address(letter: char) -> String {
    format!("5{}", letter.to_string().repeat(94))
}

/// An order on the market is its buyer's, its seller's and the mediators', and each has only the buttons that are theirs at that moment.
/// Whoever runs a market can't decide who gets the money in it (§45): not by being given both roles, in either order or by any road, and
/// not for an order that already had them as its mediator.
#[tokio::test]
async fn a_keeper_of_the_market_is_never_its_mediator_however_they_came_by_it() {
    let s = staffed("market", "keeper-mediator").await;
    let site = open(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../samples/market/market.webcraft")).backend;
    let (sam, bo, mia, kit) = (s.sign_up("sam").await, s.sign_up("bobby").await, s.staff("mia", "mediator").await, s.staff("kit", "keeper").await);
    let data = s.data.clone();
    tokio::task::spawn_blocking(move || {
        use webcraft_serve::admin::{CodeFor, code, grant, list};
        for (name, role) in [("mia", "keeper"), ("kit", "mediator")] {
            let who = list(&data).expect("lists").into_iter().find(|p| p.name.as_deref() == Some(name)).expect("the account");
            let said = grant(&data, &site, &who.id, role).expect_err("refused").to_string();
            assert!(said.contains("nobody be both mediator and keeper"), "{said}");
        }
        let both = ["keeper".to_owned(), "mediator".to_owned()];
        assert!(code(&data, Some(SignUp::Invite), &site, &both, CodeFor::Name("ann")).is_err());
    })
    .await
    .expect("joins");

    let shop = [("name", "Spoon Bench"), ("about", "Spoons."), ("sends", "Anywhere"), ("signs", &test_address('s'))];
    s.post("/shops/open", &sam, &shop).await;
    let thing = [("title", "Oak spoon"), ("kind", "Made by hand"), ("words", "Oiled."), ("price", "42000"), ("stock", "2")];
    s.post("/things/add", &sam, &thing).await;
    let id = s.first("/", "", "/thing/").await;
    let path = s.post("/orders/ask", &bo, &[("thing", &id), ("address", "7 Quay Street")]).await.header("location").expect("one").to_owned();
    let order = path.trim_start_matches("/order/").to_owned();
    s.post("/orders/agree", &sam, &[("order", &order)]).await;
    let stand = [("order", order.as_str()), ("signs", &test_address('m')), ("printed", "On mia.example")];
    assert_eq!(s.post("/disputes/stand", &kit, &stand).await.status, 403);
    assert_eq!((s.post("/disputes/stand", &mia, &stand).await.status, s.get(&path, &mia).await.status), (303, 200));

    // The mediator of an order becomes a keeper by a road that asked nobody, such as an older file. From then on every door is shut, those of
    // the order they already stood in too, and none of it says that it was ever open.
    let roles = async |json: &'static str| {
        let pool = sqlx::SqlitePool::connect(&format!("sqlite://{}", s.data.join("site.db").display())).await.expect("opens");
        sqlx::query("UPDATE _webcraft_people SET roles = ?1 WHERE name = 'mia'").bind(json).execute(&pool).await.expect("written");
        pool.close().await;
    };
    for given in [r#"["mediator","keeper"]"#, r#"["keeper","mediator"]"#] {
        roles(given).await;
        let steps = (s.count("steps").await, s.count("letters").await, s.count("parcels").await);
        assert_eq!((s.get(&path, &mia).await.status, s.get("/disputes.html", &mia).await.status), (404, 403));
        assert_eq!(s.get(&format!("/settle/{order}"), &mia).await.status, 403);
        assert_eq!(s.get("/keepers.html", &mia).await.status, 200, "still a keeper");
        for flow in [
            "/disputes/stand",
            "/disputes/settle",
            "/orders/key-mediator",
            "/orders/letter-mediator",
            "/orders/finished-mediator",
            "/orders/box-mediator",
        ] {
            assert_eq!(s.post(flow, &mia, &[("order", &order)]).await.status, 403, "{flow}");
        }
        assert_eq!((s.count("steps").await, s.count("letters").await, s.count("parcels").await), steps);
    }
    // Once they no longer run it they are what they were.
    roles(r#"["mediator"]"#).await;
    assert_eq!(s.get(&path, &mia).await.status, 200);
}

#[tokio::test]
async fn an_order_is_dealt_with_by_its_two_sides_and_a_mediator_and_seen_by_nobody_else() {
    let s = staffed("market", "market").await;
    let (sam, bo, ada) = (s.sign_up("sam").await, s.sign_up("bobby").await, s.sign_up("una").await);
    let (kit, mia) = (s.staff("kit", "keeper").await, s.staff("mia", "mediator").await);
    let thing = |stock: &'static str| {
        [("title", "Oak spoon"), ("kind", "Made by hand"), ("words", "Eleven inches, oiled."), ("price", "42000"), ("stock", stock)]
    };
    // Without a shop there is nothing to add to. Its name is on it, and not its owner's.
    s.post("/things/add", &sam, &thing("1")).await;
    assert_eq!(s.count("things").await, 0);
    let shop = [("name", "Spoon Bench"), ("about", "Spoons."), ("sends", "Anywhere"), ("signs", &test_address('s'))];
    assert!(s.sent("/shops/open", &sam, &shop).await.contains("Spoon Bench"));
    assert!(s.sent("/things/add", &sam, &thing("1")).await.contains("Price in thousandths of a test Monero: 42000"));
    let id = s.first("/", "", "/thing/").await;
    let public = s.read(&format!("/thing/{id}"), "").await;
    assert!(public.contains("Order it") && !public.contains("sam") && !public.contains("It isn't for sale now"), "{public}");

    // Its photo is anyone's to see and its seller's to change, and the words for it have the thing's name in front.
    let mut photo = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_pixel(1400, 700, image::Rgb([120, 80, 40])).write_to(&mut photo, image::ImageFormat::Jpeg).expect("writes");
    let (photo, thing_1) = (photo.into_inner(), thing("1"));
    let form: Vec<(&str, &str)> = thing_1.iter().copied().chain([("thing", id.as_str()), ("photo_shows", "one spoon on a bench")]).collect();
    let change = async |who: &str| s.post_with_photo("/things/change", who, &form, &photo).await;
    change(&bo).await;
    assert_eq!(s.count("_pictures").await, 0, "it isn't his to change");
    assert_eq!(change(&sam).await.status, 303);
    let at = async || {
        let page = s.read(&format!("/thing/{id}"), "").await;
        Some(
            page.split_once("src=\"/_webcraft/pictures/")?
                .1
                .split_once("\" width=\"1000\" height=\"500\" alt=\"Oak spoon: one spoon on a bench\"")?
                .0
                .to_owned(),
        )
    };
    let first = at().await.expect("the photo");
    assert_eq!(s.get(&format!("/_webcraft/pictures/{first}"), "").await.status, 200);
    // Saved again with no file chosen, the thing keeps its photo.
    let edit = format!("/thing-edit/{id}");
    s.send(&sam, &s.as_opened(&edit, &sam).await).await;
    assert_eq!(at().await.as_ref(), Some(&first));
    assert!(s.sent("/things/photo-off", &bo, &[("thing", &id)]).await.contains("That isn't yours to change"));
    assert!(s.read(&edit, &sam).await.contains("Take the photo off"));
    s.sent("/things/photo-off", &sam, &[("thing", &id)]).await;
    assert!(at().await.is_none() && !s.read(&edit, &sam).await.contains("Take the photo off"));
    assert_eq!((s.get(&format!("/_webcraft/pictures/{first}"), "").await.status, s.count("_pictures").await), (404, 0));
    change(&sam).await;

    // One was made, so one is sold; and nobody buys from their own shop.
    let ask = async |who: &str| s.post("/orders/ask", who, &[("thing", &id), ("address", "7 Quay Street")]).await;
    assert!(ask(&sam).await.text().contains("You can't order that now"));
    let path = ask(&bo).await.header("location").expect("the order").to_owned();
    assert!(ask(&ada).await.text().contains("You can't order that now") && s.count("orders").await == 1);

    // Anyone else is told that it isn't there, a keeper too, and no list of theirs has it.
    for (who, status) in [(&bo, 200), (&sam, 200), (&mia, 200), (&ada, 404), (&kit, 404)] {
        assert_eq!(s.get(&path, who).await.status, status);
    }
    assert_eq!(s.get(&path, "").await.status, 303, "to sign in");
    assert!(!s.read("/orders.html", &ada).await.contains("Oak spoon") && s.read("/orders.html", &sam).await.contains("For bobby"));
    assert_eq!((s.get("/disputes.html", &kit).await.status, s.get("/disputes.html", &mia).await.status), (403, 200));

    let order = path.trim_start_matches("/order/").to_owned();
    let act = async |who: &str, flow: &str, words: &str| s.sent(&format!("/orders/{flow}"), who, &[("order", &order), ("words", words)]).await;
    let sees = async |who: &str, buttons: &[&str]| {
        let page = s.read(&path, who).await;
        let all = [
            "Yes, I will send it",
            "No, call it off",
            "Take the order back",
            "It is on its way<",
            "It came, and it is right",
            "Ask a mediator",
            "Send it<",
            "It is right now",
            "Call the order off",
            "Send the review",
            "Leave the key",
            "Leave it for the other two",
            "My wallet is finished",
            "I have paid",
            "It is in, and I can spend it",
            "Leave it<",
            "I have the money",
            "Give it back",
        ];
        let there: Vec<&str> = all.into_iter().filter(|b| page.contains(&format!(">{}<", b.trim_end_matches('<')))).collect();
        assert_eq!(there, buttons, "{page}");
    };
    sees(&sam, &["Yes, I will send it", "No, call it off"]).await;
    sees(&bo, &["Take the order back"]).await;
    // The page leaves a button out, and the flow behind it refuses all the same.
    for (who, flow) in [(&bo, "agree"), (&sam, "sent"), (&sam, "take-back"), (&bo, "arrived"), (&ada, "agree"), (&mia, "say-wrong")] {
        assert!(act(who, flow, "x").await.contains("That can't be done now"), "{flow}");
    }
    // The three of them make the order's wallet: nobody writes before a mediator stands there, and that isn't one of the two.
    act(&sam, "agree", "").await;
    let letter = |by: &str, round: u8| format!("{}{}", if round == 1 { "WebcraftSealed" } else { "MultisigxV2" }, format!("{by}{round}").repeat(50));
    let write = async |who: &str, by: &str, round: u8| act(who, &format!("letter-{by}"), &letter(by, round)).await;
    assert!(write(&sam, "seller", 1).await.contains("That can't be done now"));
    sees(&sam, &["No, call it off"]).await;
    let stand = async |who: &str| {
        s.post("/disputes/stand", who, &[("order", &order), ("signs", &test_address('m')), ("printed", "On mia.example since May")]).await
    };
    assert_eq!(stand(&kit).await.status, 403);
    assert!(s.read("/disputes.html", &mia).await.contains(&format!("/stand/{order}")));
    stand(&mia).await;
    assert!(
        s.sent("/disputes/stand", &mia, &[("order", &order), ("signs", &test_address('x')), ("printed", "Here")])
            .await
            .contains("You can't settle that one")
    );
    sees(&sam, &["No, call it off", "Leave the key", "Leave it for the other two"]).await;
    // The helper's keys come before the first step, once each, from each of the three alone. A sealed first message is as good as a plain one.
    let key = |by: &str| format!("WebcraftKey{}", by.repeat(150));
    assert!(act(&sam, "key-seller", &letter("seller", 1)).await.contains("words must begin with WebcraftKey"));
    assert!(act(&sam, "key-seller", &key("seller")).await.contains(&key("seller")) && s.read(&path, &bo).await.contains(&key("seller")));
    assert!(act(&sam, "key-seller", &key("another")).await.contains("That can't be done now"));
    assert!(act(&sam, "key-buyer", &key("another")).await.contains("That can't be done now"));
    assert_eq!(s.post("/orders/key-mediator", &bo, &[("order", &order), ("words", &key("another"))]).await.status, 403);
    assert!(act(&sam, "letter-seller", "4".repeat(120).as_str()).await.contains("words must begin with Multisigx or WebcraftSealed"));
    for round in 1..=3 {
        // Whoever writes sees nothing of the others' before all three are in, and nobody writes twice in one step or for someone else.
        assert!(!write(&sam, "seller", round).await.contains(&letter("seller", round)));
        assert!(write(&sam, "seller", round).await.contains("That can't be done now"));
        assert!(write(&sam, "buyer", round).await.contains("That can't be done now"));
        write(&mia, "mediator", round).await;
        let page = write(&bo, "buyer", round).await;
        assert!(["buyer", "seller", "mediator"].iter().all(|by| page.contains(&letter(by, round))), "{page}");
        assert!(page.contains(&format!("You are at step {}", round + 1)) && round == 1 || !page.contains(&letter("seller", round - 1)), "{page}");
    }

    // A real address, the one that a wallet shows too early, and one that the others don't have are each refused in words. Nobody is shown it
    // before all three have it.
    let wallet = test_address('w');
    let finish = async |who: &str, by: &str, wallet: &str| {
        let proof = format!("TW9uZXJvIG11bHRpc2lnIGV4cG9yd{}", "A".repeat(200));
        let sent = [("order", order.as_str()), ("wallet", wallet), ("proof", &proof), ("signature", &format!("SigV2{}", "s".repeat(90)))];
        s.sent(&format!("/orders/finished-{by}"), who, &sent).await
    };
    for (wrong, why) in [
        (format!("4{}", "w".repeat(94)), "wallet must begin with 5"),
        (format!("5{}{}", "1".repeat(40), "w".repeat(54)), "wallet must not have 1111111111 in it"),
        (format!("5{}", "w".repeat(90)), "wallet must be at least 95 characters long"),
    ] {
        assert!(finish(&sam, "seller", &wrong).await.contains(why), "{why}");
    }
    assert!(!finish(&sam, "seller", &wallet).await.contains(&wallet));
    assert!(finish(&mia, "mediator", &test_address('v')).await.contains("That isn't the address the others have"));
    assert!(!finish(&mia, "mediator", &wallet).await.contains(&wallet));
    let ready = finish(&bo, "buyer", &wallet).await;
    assert!(
        [&wallet, "Ready to pay", "SigV2", &test_address('s'), &test_address('m'), "On mia.example since May"].iter().all(|t| ready.contains(*t)),
        "{ready}"
    );
    for limit in [
        "Test coins only",
        "experimental",
        "Any two of you three",
        "the money is gone",
        "they can't take it",
        "what the law says",
        "says nothing for 21 days",
        "make a second account",
    ] {
        assert!(ready.contains(limit) && s.read("/money.html", "").await.contains(limit), "{limit}");
    }
    assert!(!s.read(&path, &sam).await.contains(&wallet), "only the buyer pays");

    // The buyer pays, and the seller says when it is in.
    sees(&bo, &["Take the order back", "Ask a mediator", "I have paid"]).await;
    assert!(act(&bo, "i-paid", "not a number").await.contains("words must hold only digits and the letters a to f"));
    assert!(act(&bo, "i-paid", &"ab".repeat(32)).await.contains(&"ab".repeat(32)));
    sees(&sam, &["Ask a mediator", "It is in, and I can spend it"]).await;
    act(&sam, "came-in", "").await;
    sees(&sam, &["It is on its way<", "Ask a mediator", "Leave it<", "Give it back"]).await;
    act(&sam, "sent", "").await;
    sees(&bo, &["It came, and it is right", "Ask a mediator", "Leave it<"]).await;
    // A buyer who says nothing is reminded twice, and then it is on the mediators' desk. Nobody else is reminded of it.
    let sent = async |days: i64| {
        let pool = sqlx::SqlitePool::connect(&format!("sqlite://{}", s.data.join("site.db").display())).await.expect("opens");
        let day = (chrono::Utc::now() - chrono::Duration::days(days)).format("%Y-%m-%d").to_string();
        sqlx::query("UPDATE orders SET moved = ?1").bind(day).execute(&pool).await.expect("written");
        pool.close().await;
        let [mine, theirs, desk] = [("/orders.html", &bo), ("/orders.html", &sam), ("/disputes.html", &mia)].map(|(page, who)| s.read(page, who));
        let (mine, theirs, desk) = (mine.await, theirs.await, desk.await);
        assert!(mine.contains("After 21 days without a word the seller has the money") && !theirs.contains("days ago. From"));
        (mine.contains("Sent more than 7 days ago. From"), mine.contains("Last reminder, sent more than 14 days ago"), desk.contains("Oak spoon"))
    };
    for (days, told) in [(0, (false, false, false)), (8, (true, false, false)), (15, (false, true, false)), (22, (false, true, true))] {
        assert_eq!(sent(days).await, told, "after {days} days");
    }
    assert!(act(&bo, "say-wrong", "It came in two halves.").await.contains("In dispute"));
    sees(&bo, &["Send it<", "It is right now", "Leave it<"]).await;
    sees(&sam, &["Send it<", "Leave it<", "Give it back"]).await;
    act(&sam, "say-more", "It left here whole.").await;

    // The mediator reads both sides where they wrote, and decides. The address goes with the order's end.
    let desk = s.first("/disputes.html", &mia, "/settle/").await;
    let page = s.read(&format!("/settle/{desk}"), &mia).await;
    assert!(["two halves", "left here whole", "7 Quay Street", "Said yes", "Have the same wallet"].iter().all(|t| page.contains(t)), "{page}");
    let settle = [("order", order.as_str()), ("decision", "They share it, as the words say"), ("words", "Half each.")];
    assert_eq!(s.post("/disputes/settle", &kit, &settle).await.status, 403);
    let settled = s.sent("/disputes/settle", &mia, &settle).await;
    assert!(settled.contains("Half each.") && !settled.contains("Quay Street") && !settled.contains(">Settle it<"), "{settled}");
    assert!(s.sent("/disputes/settle", &mia, &settle).await.contains("You can't settle that one"));

    // The mediator and either side pass what their wallets wrote, and whoever was paid says so. Then there is nothing left to pass.
    let parcel = "aB3+/=".repeat(30);
    let pass = async |who: &str, by: &str| {
        s.sent(&format!("/orders/box-{by}"), who, &[("order", &order), ("what", "What my wallet exported"), ("words", &parcel)]).await
    };
    assert!(pass(&mia, "mediator").await.contains(&parcel) && s.read(&path, &sam).await.contains(&parcel));
    assert!(pass(&bo, "mediator").await.contains("You can't use this"));
    assert!(pass(&sam, "buyer").await.contains("That can't be done now"));
    act(&sam, "seller-has-it", "").await;
    assert!(pass(&sam, "seller").await.contains("That can't be done now"));

    // The buyer reviews it once, without a name.
    sees(&sam, &[]).await;
    let review = [("order", order.as_str()), ("verdict", "Not good"), ("words", "Broke on the way.")];
    assert!(s.sent("/orders/review", &sam, &review).await.contains("That can't be done now"));
    let shop = s.sent("/orders/review", &bo, &review).await;
    assert!(shop.contains("Not good: 1") && shop.contains("Good: 0") && shop.contains("Broke on the way.") && !shop.contains("bobby"), "{shop}");
    assert!(s.sent("/orders/review", &bo, &review).await.contains("That can't be done now"));
    sees(&bo, &[]).await;

    // A keeper reads a report that says nothing of who sent it, takes the thing down and closes the shop, each with a public reason.
    s.sent("/things/report", &ada, &[("thing", &id), ("what", "It isn't allowed here"), ("more", "")]).await;
    let desk = s.read("/keepers.html", &kit).await;
    assert!(desk.contains("It isn't allowed here") && !desk.contains("una") && !desk.contains("Quay"), "{desk}");
    s.sent("/keepers/take-down", &kit, &[("thing", &id), ("why", "Not a spoon.")]).await;
    assert_eq!(s.count("_pictures").await, 0, "and its photo goes at once");
    s.sent("/things/put-back", &sam, &[("thing", &id)]).await;
    assert!(!s.read("/find.html", "").await.contains("Oak spoon") && s.read(&format!("/thing/{id}"), "").await.contains("It isn't for sale now"));
    let shop = s.hidden(&format!("/shop-edit/{}", s.first("/my-shop.html", &sam, "/shop-edit/").await), &sam, "shop").await;
    s.sent("/keepers/shut", &kit, &[("shop", &shop), ("why", "Sold a fork.")]).await;
    assert!(s.sent("/things/add", &sam, &thing("3")).await.contains("Your shop is closed"));
    assert!(s.read(&format!("/shop/{shop}"), "").await.contains("The keepers closed this shop"));
    let log = s.read("/log.html", "").await;
    assert!(log.contains("Not a spoon.") && log.contains("Sold a fork.") && !log.contains("Spoon Bench"), "{log}");
    s.running.stop().await;
}
