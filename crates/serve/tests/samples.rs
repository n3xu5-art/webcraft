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
use webcraft_model::{Access, Profile, ProviderKind, SignUp, Site};
use webcraft_serve::{Options, Running, start};

const PASSWORD: &str = "correct horse battery staple";
/// The id of no row, shaped as one.
const NOBODY: &str = "00000000000000000000000000000000";
/// The CRM's flows for the sales team, each with a form that would pass its checks if the sender were allowed and its contact were there.
const STAFF: [(&str, &[(&str, &str)]); 3] = [
    ("/contacts/add", &[("name", "Ada Park")]),
    ("/contacts/log", &[("contact", NOBODY), ("how", "Call"), ("day", "2027-01-05"), ("note", "Hello")]),
    ("/deals/add", &[("contact", NOBODY), ("title", "Posters"), ("amount", "120"), ("stage", "New"), ("expected", "2027-02-10")]),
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
        parse(&exchange(self.addr, &raw).await, false)
    }

    async fn get(&self, path: &str, cookie: &str) -> Reply {
        self.request("GET", path, &[("Cookie", cookie)], b"").await
    }

    async fn post(&self, path: &str, cookie: &str, pairs: &[(&str, &str)]) -> Reply {
        let body = form_urlencoded::Serializer::new(String::new()).extend_pairs(pairs).finish();
        let headers = [("Cookie", cookie), ("Sec-Fetch-Site", "same-origin"), ("Content-Type", "application/x-www-form-urlencoded")];
        self.request("POST", path, &headers, body.as_bytes()).await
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
            webcraft_serve::admin::grant(&data, &[role.to_owned()], &who.id, role).expect("granted");
        })
        .await
        .expect("joins");
        session
    }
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
    let ada = s.contact(&s.seller("kit").await, "Ada Park").await;
    let member = s.sign_up("sam").await;
    for who in ["", member.as_str()] {
        let refused = if who.is_empty() { 303 } else { 403 };
        for (path, sent) in STAFF {
            assert_eq!(s.post(path, who, sent).await.status, refused, "{path}");
        }
        for page in ["/leads.html", "/contacts.html", "/deals.html", "/calendar.html", ada.as_str()] {
            let r = s.get(page, who).await;
            assert!(r.status == refused && !r.text().contains("Ada Park"), "{page}: {}", r.text());
        }
    }
    assert_eq!((s.count("contacts").await, s.count("activities").await, s.count("deals").await), (1, 0, 0));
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
    s.running.stop().await;
}

#[tokio::test]
async fn nothing_is_kept_for_a_contact_that_is_not_there() {
    let s = crm("crm-missing").await;
    let kit = s.seller("kit").await;
    for (path, sent) in STAFF.iter().filter(|(path, _)| *path != "/contacts/add") {
        assert_eq!(s.post(path, &kit, sent).await.status, 404, "{path}");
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
    let read = s.get("/messages.html", &s.staff("kit", "shop").await).await.text();
    for shown in ["Bo &lt;i&gt;Reyes&lt;/i&gt;", "bo@example.org", "A repair", "The chain slips.<br>Can you look?"] {
        assert!(read.contains(shown), "{shown} in {read}");
    }
    let mail = s.only_mail();
    assert!(!mail.contains("Reyes") && !mail.contains("example.org") && !mail.contains("chain"), "{mail}");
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
    for (title, day) in [("The Moth Choir", "2027-03-05"), ("Bo Reyes", "2027-02-12")] {
        assert_eq!(s.post("/nights", &crew, &night(title, day)).await.header("location"), Some("/calendar.html"), "{title}");
    }

    let list = s.get("/", "").await.text();
    let places: Vec<Option<usize>> = ["February 2027", "Bo Reyes", "March 2027", "The Moth Choir"].iter().map(|t| list.find(t)).collect();
    assert!(places.iter().all(Option::is_some) && places.is_sorted(), "by month, soonest first: {list}");
    assert!(!list.contains("Uninvited"), "{list}");

    let month = s.get("/calendar.html?month=2027-03", "").await.text();
    let link = month.split_once("href=\"/night/").and_then(|(_, rest)| rest.split('"').next()).expect("a link to the night");
    let page = s.get(&format!("/night/{link}"), "").await;
    assert!(page.status == 200 && page.text().contains("The Moth Choir"), "{}", page.text());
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
async fn a_tip_is_kept_locked_and_only_a_reader_fetches_it() {
    let s = staffed("tipline", "tipline").await;
    let tip = [("message", "The bridge money went to a boat"), ("contact", "wren at the ferry steps")];
    let thanks = s.post("/tip", "", &tip).await;
    assert!(thanks.status == 200 && thanks.text().contains("Your tip is locked"), "{}", thanks.text());
    assert!(!s.only_mail().contains("boat"));

    assert_eq!(s.get("/desk.html", "").await.status, 303);
    let passer = s.sign_up("ada").await;
    assert_eq!(s.get("/desk.html", &passer).await.status, 403);
    let reader = s.staff("kit", "reader").await;
    let desk = s.get("/desk.html", &reader).await.text();
    // The locked message is in the link itself, so only someone who may read the page has it.
    let link = desk.split_once("href=\"data:").and_then(|(_, rest)| rest.split('"').next()?.split_once(',')).expect("a link that holds the file").1;
    let locked = form_urlencoded::parse(format!("file={link}").as_bytes()).next().expect("a file").1.into_owned();
    assert!(!desk.contains("boat") && unlock(&s.key, &locked).contains("The bridge money went to a boat"), "{locked}");
    s.running.stop().await;
}
