//! `webcraft-cli people` (WC-24c) on a data folder with no server running: list, grant, revoke and forget, each refusal with its
//! sentence, an id prefix, and a prefix that names two people. Nothing it prints holds a `sub` or the issuer's address.

mod common;

use std::path::{Path, PathBuf};
use std::process::Output;

use common::{fresh_folder, run};
use sqlx::Row;
use webcraft_model::file::{from_json, to_json};

const MEMBERS: &str = include_str!("../../../docs/examples/wc24a/members.webcraft");
const ISSUER: &str = "https://idp-secret-issuer.test";

// Two ids that share their first eight characters, and one that doesn't. Made-up 43-character base64url texts.
const ALICE: &str = "AAAAAAAAaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const ALICE_TWIN: &str = "AAAAAAAAbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const BOB: &str = "BBBBBBBBcccccccccccccccccccccccccccccccccc0";

/// The members example with a second role.
fn site_file(folder: &Path) -> PathBuf {
    let mut site = from_json(MEMBERS).expect("the example opens");
    site.backend.roles.push("moderator".to_owned());
    let path = folder.join("site.webcraft");
    std::fs::write(&path, to_json(&site).expect("saves")).expect("writes the site");
    path
}

async fn pool(data: &Path) -> sqlx::SqlitePool {
    sqlx::SqlitePool::connect(&format!("sqlite://{}?mode=rwc", data.join("site.db").display())).await.expect("opens the database")
}

/// A data folder holding what a served site's sign-in keeps: three people, one of them with a session.
fn seed(folder: &Path) -> PathBuf {
    let data = folder.join("data");
    std::fs::create_dir(&data).expect("makes the data folder");
    tokio::runtime::Builder::new_current_thread().enable_all().build().expect("a runtime").block_on(async {
        let pool = pool(&data).await;
        for sql in [
            "CREATE TABLE _webcraft_people (id TEXT PRIMARY KEY NOT NULL, issuer TEXT NOT NULL, sub TEXT NOT NULL, name TEXT, roles TEXT NOT NULL DEFAULT '[]', created INTEGER NOT NULL, provider TEXT NOT NULL DEFAULT '', UNIQUE (issuer, sub))",
            "CREATE TABLE _webcraft_sessions (hash TEXT PRIMARY KEY NOT NULL, person TEXT NOT NULL REFERENCES _webcraft_people (id) ON DELETE CASCADE, provider TEXT NOT NULL, created INTEGER NOT NULL, last_used INTEGER NOT NULL)",
            "CREATE TABLE posts (id TEXT PRIMARY KEY NOT NULL, author TEXT NOT NULL)",
        ] {
            sqlx::query(sql).execute(&pool).await.expect("makes a table");
        }
        for (n, (id, sub, name, roles)) in
            [(ALICE, "sub-of-alice", Some("Alice"), "[\"editor\"]"), (ALICE_TWIN, "sub-of-twin", None, "[]"), (BOB, "sub-of-bob", Some("Bob\u{1b}[31m"), "[]")].into_iter().enumerate()
        {
            sqlx::query("INSERT INTO _webcraft_people (id, issuer, sub, name, roles, created, provider) VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'alpha')")
                .bind(id)
                .bind(ISSUER)
                .bind(sub)
                .bind(name)
                .bind(roles)
                .bind(n as i64)
                .execute(&pool)
                .await
                .expect("adds a person");
        }
        sqlx::query("INSERT INTO _webcraft_sessions (hash, person, provider, created, last_used) VALUES ('h1', ?1, 'alpha', 1, 1), ('h2', ?2, 'alpha', 1, 1)")
            .bind(BOB)
            .bind(ALICE)
            .execute(&pool)
            .await
            .expect("adds sessions");
        sqlx::query("INSERT INTO posts (id, author) VALUES ('p1', ?1)").bind(BOB).execute(&pool).await.expect("adds a post");
        pool.close().await;
    });
    data
}

fn people(site: &Path, data: &Path, rest: &[&str]) -> Output {
    let mut args: Vec<&std::ffi::OsStr> = vec!["people".as_ref(), site.as_ref(), "--data".as_ref(), data.as_ref()];
    args.extend(rest.iter().map(std::ffi::OsStr::new));
    run(&args)
}

fn out(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn err(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

fn count(data: &Path, sql: &'static str) -> i64 {
    tokio::runtime::Builder::new_current_thread().enable_all().build().expect("a runtime").block_on(async {
        let pool = pool(data).await;
        let n = sqlx::query(sql).fetch_one(&pool).await.expect("runs").get::<i64, _>(0);
        pool.close().await;
        n
    })
}

fn roles_of(data: &Path, id: &'static str) -> String {
    tokio::runtime::Builder::new_current_thread().enable_all().build().expect("a runtime").block_on(async {
        let pool = pool(data).await;
        let roles =
            sqlx::query("SELECT roles FROM _webcraft_people WHERE id = ?1").bind(id).fetch_one(&pool).await.expect("a person").get::<String, _>(0);
        pool.close().await;
        roles
    })
}

fn refused(o: &Output, sentence: &str) {
    assert_eq!(o.status.code(), Some(1), "stdout: {} stderr: {}", out(o), err(o));
    assert!(out(o).is_empty(), "{}", out(o));
    let e = err(o);
    assert_eq!(e.lines().count(), 1, "{e}");
    assert!(e.starts_with("webcraft-cli: ") && e.contains(sentence), "wanted {sentence:?} in {e}");
    for secret in [ISSUER, "sub-of-"] {
        assert!(!e.contains(secret), "{e}");
    }
}

#[test]
fn list_prints_each_person_and_never_sub_or_the_issuer() {
    let folder = fresh_folder("people-list");
    let (site, data) = (site_file(&folder), seed(&folder));

    let text = people(&site, &data, &["list"]);
    assert!(text.status.success(), "{}", err(&text));
    let lines: Vec<String> = out(&text).lines().map(str::to_owned).collect();
    assert_eq!(lines, [format!("{ALICE}  Alice  alpha  editor"), format!("{ALICE_TWIN}  -  alpha  -"), format!("{BOB}  Bob[31m  alpha  -")]);
    for secret in [ISSUER, "sub-of-", "\u{1b}"] {
        assert!(!out(&text).contains(secret), "{}", out(&text));
    }

    let json = people(&site, &data, &["list", "--json"]);
    assert!(json.status.success(), "{}", err(&json));
    let rows: serde_json::Value = serde_json::from_str(&out(&json)).expect("JSON");
    assert_eq!(rows[0], serde_json::json!({"id": ALICE, "name": "Alice", "provider": "alpha", "roles": ["editor"]}));
    assert_eq!(rows[1]["name"], serde_json::Value::Null);
    assert_eq!(rows.as_array().map(Vec::len), Some(3));
    for secret in [ISSUER, "sub-of-"] {
        assert!(!out(&json).contains(secret), "{}", out(&json));
    }
    std::fs::remove_dir_all(&folder).expect("removes the folder this test created");
}

#[test]
fn grant_and_revoke_change_one_role_and_say_when_there_was_nothing_to_do() {
    let folder = fresh_folder("people-roles");
    let (site, data) = (site_file(&folder), seed(&folder));

    // A prefix that names one person is taken.
    let done = people(&site, &data, &["grant", "BBBBBBBB", "moderator"]);
    assert!(done.status.success(), "{}", err(&done));
    assert!(out(&done).starts_with("granted"), "{}", out(&done));
    assert_eq!(roles_of(&data, BOB), "[\"moderator\"]");
    // Again: it says so and changes nothing.
    let again = people(&site, &data, &["grant", BOB, "moderator"]);
    assert!(again.status.success());
    assert!(out(&again).contains("already have that role; nothing changed"), "{}", out(&again));
    assert_eq!(roles_of(&data, BOB), "[\"moderator\"]");
    // A second role is added beside the first; a whole id works too.
    assert!(people(&site, &data, &["grant", BOB, "editor"]).status.success());
    assert_eq!(roles_of(&data, BOB), "[\"moderator\",\"editor\"]");
    // Revoke takes one and leaves the other; revoking what isn't there says so.
    let gone = people(&site, &data, &["revoke", BOB, "moderator"]);
    assert!(out(&gone).starts_with("revoked"), "{}", out(&gone));
    assert_eq!(roles_of(&data, BOB), "[\"editor\"]");
    let nothing = people(&site, &data, &["revoke", BOB, "moderator"]);
    assert!(nothing.status.success());
    assert!(out(&nothing).contains("don't have that role; nothing changed"), "{}", out(&nothing));
    assert_eq!(roles_of(&data, BOB), "[\"editor\"]");
    std::fs::remove_dir_all(&folder).expect("removes the folder this test created");
}

#[test]
fn each_refusal_says_why_in_one_sentence_and_changes_nothing() {
    let folder = fresh_folder("people-refusals");
    let (site, data) = (site_file(&folder), seed(&folder));

    refused(&people(&site, &data, &["grant", BOB, "admin"]), "that isn't one of the site's roles: the site's roles are editor, moderator");
    refused(&people(&site, &data, &["revoke", BOB, "admin"]), "that isn't one of the site's roles");
    refused(&people(&site, &data, &["grant", "ZZZZZZZZZZ", "editor"]), "there is no such person");
    refused(&people(&site, &data, &["grant", "BBBBBB", "editor"]), "at least the first 8 characters");
    refused(&people(&site, &data, &["grant", "AAAAAAAA", "editor"]), "more than one person's id");
    refused(&people(&site, &data, &["forget", "AAAAAAAA"]), "more than one person's id");
    refused(&people(&site, &data, &["forget", "nobody-at-all"]), "there is no such person");
    // A data folder no site was served on.
    refused(&people(&site, &folder.join("elsewhere"), &["list"]), "there is no site.db");
    assert_eq!(count(&data, "SELECT COUNT(*) FROM _webcraft_people"), 3);
    assert_eq!(roles_of(&data, BOB), "[]");
    assert_eq!(roles_of(&data, ALICE), "[\"editor\"]");
    std::fs::remove_dir_all(&folder).expect("removes the folder this test created");
}

#[test]
fn forget_deletes_the_person_and_their_sessions_but_not_what_they_wrote() {
    let folder = fresh_folder("people-forget");
    let (site, data) = (site_file(&folder), seed(&folder));

    let done = people(&site, &data, &["forget", "BBBBBBBB"]);
    assert!(done.status.success(), "{}", err(&done));
    assert!(out(&done).contains("rows they wrote keep the id"), "{}", out(&done));
    assert_eq!(count(&data, "SELECT COUNT(*) FROM _webcraft_people"), 2);
    assert_eq!(count(&data, "SELECT COUNT(*) FROM _webcraft_sessions"), 1, "only Bob's session went");
    let listed = out(&people(&site, &data, &["list"]));
    assert!(!listed.contains(BOB), "{listed}");
    assert_eq!(count(&data, "SELECT COUNT(*) FROM posts WHERE author = 'BBBBBBBBcccccccccccccccccccccccccccccccccc0'"), 1, "the row keeps the id");
    // They are gone: forgetting again is a refusal.
    refused(&people(&site, &data, &["forget", BOB]), "there is no such person");
    std::fs::remove_dir_all(&folder).expect("removes the folder this test created");
}

#[test]
fn a_data_folder_with_no_people_lists_nothing_and_serve_help_names_owner() {
    let folder = fresh_folder("people-empty");
    let site = site_file(&folder);
    let data = folder.join("data");
    std::fs::create_dir(&data).expect("makes the data folder");
    // A database that has never had sign-in: no table of people, so no one.
    tokio::runtime::Builder::new_current_thread().enable_all().build().expect("a runtime").block_on(async {
        let pool = pool(&data).await;
        sqlx::query("CREATE TABLE posts (id TEXT PRIMARY KEY NOT NULL)").execute(&pool).await.expect("makes a table");
        pool.close().await;
    });
    let none = people(&site, &data, &["list"]);
    assert!(none.status.success(), "{}", err(&none));
    assert!(out(&none).is_empty());
    assert_eq!(out(&people(&site, &data, &["list", "--json"])).trim(), "[]");
    refused(&people(&site, &data, &["grant", "AAAAAAAA", "editor"]), "there is no such person");

    let help = run(&["people".as_ref(), "--help".as_ref()]);
    assert!(out(&help).contains("forget"), "{}", out(&help));
    let forget = run(&["people".as_ref(), "x.webcraft".as_ref(), "forget".as_ref(), "--help".as_ref()]);
    assert!(out(&forget).contains("keep their id, which then names no one"), "{}", out(&forget));
    let serve = run(&["serve".as_ref(), "--help".as_ref()]);
    assert!(out(&serve).contains("--owner"), "{}", out(&serve));
    std::fs::remove_dir_all(&folder).expect("removes the folder this test created");
}

/// The members example with its providers replaced by one of local accounts that lets people in as `sign_up` says.
fn local_site_file(folder: &Path, sign_up: webcraft_model::SignUp) -> PathBuf {
    let mut site = from_json(MEMBERS).expect("the example opens");
    site.backend.auth =
        vec![webcraft_model::Provider { id: "here".into(), kind: webcraft_model::ProviderKind::Local { sign_up }, label: "Sign in here".into() }];
    let path = folder.join("local.webcraft");
    std::fs::write(&path, to_json(&site).expect("saves")).expect("writes the site");
    path
}

#[test]
fn add_prints_a_code_for_one_name_and_a_closed_site_refuses_invite() {
    let folder = fresh_folder("people-local-closed");
    let site = local_site_file(&folder, webcraft_model::SignUp::Closed);
    let data = seed(&folder);

    let added = people(&site, &data, &["add", "Ada_1"]);
    assert!(added.status.success(), "{}", err(&added));
    let first = out(&added).lines().next().expect("a code line").to_owned();
    // 24 characters of Crockford base32 in six groups of four, joined by five dashes.
    assert_eq!(first.chars().count(), 29, "{first}");
    assert!(first.split('-').all(|g| g.len() == 4 && g.chars().all(|c| c.is_ascii_alphanumeric())), "{first}");
    assert_eq!(first.matches('-').count(), 5, "{first}");
    assert!(out(&added).contains("only for that name"), "{}", out(&added));
    // Only its hash is kept: the code isn't in the database.
    assert_eq!(count(&data, "SELECT COUNT(*) FROM _webcraft_invites"), 1);

    let invite = people(&site, &data, &["invite"]);
    refused(&invite, "sign-up on this site is closed: make a code for one name with `people add <name>`");
    assert_eq!(count(&data, "SELECT COUNT(*) FROM _webcraft_invites"), 1, "a refusal makes no code");

    let bad = people(&site, &data, &["add", "no"]);
    refused(&bad, "a name is 3 to 32 of a to z, 0 to 9, _ and -");
    std::fs::remove_dir_all(&folder).expect("removes the folder this test created");
}

#[test]
fn add_takes_roles_for_the_new_account_and_refuses_one_the_site_lacks() {
    let folder = fresh_folder("people-local-roles");
    let site = local_site_file(&folder, webcraft_model::SignUp::Closed);
    let data = seed(&folder);

    let added = people(&site, &data, &["add", "wren", "--role", "editor"]);
    assert!(added.status.success(), "{}", err(&added));
    assert!(out(&added).contains("gives them the role editor"), "{}", out(&added));
    assert_eq!(count(&data, "SELECT COUNT(*) FROM _webcraft_invites WHERE roles = '[\"editor\"]'"), 1);
    // Repeatable: both roles are kept, in the order given (the site file here has editor only, so a second one is refused).
    let bad = people(&site, &data, &["add", "ivy", "--role", "editor", "--role", "owner"]);
    refused(&bad, "that isn't one of the site's roles: the site's roles are editor");
    assert_eq!(count(&data, "SELECT COUNT(*) FROM _webcraft_invites"), 1, "a refusal makes no code");
    std::fs::remove_dir_all(&folder).expect("removes the folder this test created");
}

#[test]
fn a_site_with_no_local_provider_says_to_add_one() {
    let folder = fresh_folder("people-local-none");
    let site = site_file(&folder);
    let data = seed(&folder);
    refused(&people(&site, &data, &["add", "ada"]), "this site has no local accounts: add a provider of the local kind first");
    std::fs::remove_dir_all(&folder).expect("removes the folder this test created");
}
