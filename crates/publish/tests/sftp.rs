//! The SFTP store against a fake `sftp` program the test writes (a shell script that records its arguments and its batch script
//! and answers from files), and, `#[ignore]`d, against the real `sftp` talking to a local `sftp-server` with no network at all.
//! Nothing here contacts another computer.
#![cfg(unix)]

use std::ffi::OsString;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use webcraft_model::HostRef;
use webcraft_publish::files::{FilesHost, Layout};
use webcraft_publish::sftp::{Sftp, quote};
use webcraft_publish::store::Store;
use webcraft_publish::{Approve, DraftBuild, Host, OutFile};

/// A folder holding a fake `sftp` and what it records. The script finds its own folder from `$0`.
struct Fake {
    dir: PathBuf,
}

const SCRIPT: &str = r#"#!/bin/sh
# A fake sftp for tests. Records its arguments and its batch; answers from files next to it.
dir=$(dirname "$0")
n=$(cat "$dir/runs" 2>/dev/null || echo 0)
n=$((n + 1))
echo "$n" > "$dir/runs"
for a in "$@"; do printf '%s\n' "$a"; done > "$dir/args-$n"
pwd > "$dir/cwd-$n"
cat > "$dir/batch-$n"
if [ -f "$dir/fail" ]; then
  cat "$dir/fail" >&2
  exit "$(cat "$dir/fail-code" 2>/dev/null || echo 1)"
fi
if [ -f "$dir/sleep" ]; then sleep "$(cat "$dir/sleep")"; fi
ls_n=0
while IFS= read -r line; do
  printf 'sftp> %s\n' "$line"
  case "$line" in
    ls*|-ls*)
      ls_n=$((ls_n + 1))
      if [ -f "$dir/ls-$n-$ls_n" ]; then cat "$dir/ls-$n-$ls_n";
      elif [ -f "$dir/ls-$ls_n" ]; then cat "$dir/ls-$ls_n";
      else echo "Can't ls: \"x\" not found" >&2; exit 1; fi ;;
    get*|-get*)
      name=$(printf '%s' "$line" | awk '{print $NF}')
      if [ -f "$dir/getdata" ]; then cp "$dir/getdata" "$name"; fi ;;
  esac
done < "$dir/batch-$n"
exit 0
"#;

impl Fake {
    fn new(tag: &str) -> Fake {
        let dir = std::env::temp_dir().join(format!("webcraft-fake-sftp-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("mkdir");
        let program = dir.join("sftp");
        fs::write(&program, SCRIPT).expect("write the fake sftp");
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).expect("chmod");
        // Another test's `fork` may hold the script's write handle for a moment, and Linux refuses to run a file that
        // is open for writing ("text file busy"). Run it once until it starts, then forget that run.
        for _ in 0..200 {
            let started = std::process::Command::new(&program).stdin(std::process::Stdio::null()).status();
            if started.is_ok() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        for name in ["runs", "args-1", "batch-1", "cwd-1"] {
            let _ = fs::remove_file(dir.join(name));
        }
        Fake { dir }
    }

    fn put(&self, name: &str, text: &str) {
        fs::write(self.dir.join(name), text).expect("write");
    }

    fn runs(&self) -> usize {
        fs::read_to_string(self.dir.join("runs")).ok().and_then(|t| t.trim().parse().ok()).unwrap_or(0)
    }

    fn args(&self, n: usize) -> Vec<String> {
        fs::read_to_string(self.dir.join(format!("args-{n}"))).unwrap_or_default().lines().map(str::to_owned).collect()
    }

    fn batch(&self, n: usize) -> Vec<String> {
        fs::read_to_string(self.dir.join(format!("batch-{n}"))).unwrap_or_default().lines().map(str::to_owned).collect()
    }

    fn sftp(&self, host: &HostRef) -> Sftp {
        Sftp::new(host).expect("settings").with_search_path(self.dir.clone().into_os_string())
    }
}

impl Drop for Fake {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn host(path: &str) -> HostRef {
    HostRef::Sftp {
        id: "h1".into(),
        host: "web.example.test".into(),
        user: "me".into(),
        port: 2222,
        path: path.into(),
        gate: false,
        live_at_top: false,
        public: None,
    }
}

#[test]
fn paths_are_quoted_by_sftps_own_rules_and_unsafe_ones_are_refused() {
    assert_eq!(quote("www/a b.html").expect("space"), "\"www/a b.html\"");
    assert_eq!(quote("we\"ird.html").expect("quote"), "\"we\\\"ird.html\"");
    assert_eq!(quote("it's.html").expect("apostrophe"), "\"it's.html\"");
    assert_eq!(quote("$HOME.html").expect("dollar"), "\"$HOME.html\"", "sftp doesn't expand it, and no shell is involved");
    for bad in ["", "a\nb", "a\rb", "a\0b", "a\tb", "a*b", "a?b", "a[b", "a]b", "a{b", "a}b", "a\\b", "-rf", "~/x", "~root"] {
        assert!(quote(bad).is_err(), "{bad:?} must be refused");
    }
}

#[test]
fn the_command_line_is_fixed_and_each_argument_is_separate() {
    let fake = Fake::new("args");
    fake.put("ls-1", "");
    let mut sftp = fake.sftp(&host("www"));
    let _ = sftp.exists("index.html");
    assert_eq!(fake.runs(), 1);
    assert_eq!(
        fake.args(1),
        ["-b", "-", "-o", "BatchMode=yes", "-o", "ConnectTimeout=20", "-P", "2222", "--", "me@web.example.test"],
        "the whole command line, one argument per line"
    );
    assert_eq!(fake.batch(1), ["ls -la \"www/index.html\""]);
}

#[test]
fn hostile_settings_never_start_a_program() {
    let fake = Fake::new("hostile");
    let bad: Vec<HostRef> = vec![
        HostRef::Sftp {
            id: "h1".into(),
            host: "-oProxyCommand=touch".into(),
            user: "me".into(),
            port: 22,
            path: String::new(),
            gate: false,
            live_at_top: false,
            public: None,
        },
        HostRef::Sftp {
            id: "h1".into(),
            host: "a b".into(),
            user: "me".into(),
            port: 22,
            path: String::new(),
            gate: false,
            live_at_top: false,
            public: None,
        },
        HostRef::Sftp {
            id: "h1".into(),
            host: "h;reboot".into(),
            user: "me".into(),
            port: 22,
            path: String::new(),
            gate: false,
            live_at_top: false,
            public: None,
        },
        HostRef::Sftp {
            id: "h1".into(),
            host: "host".into(),
            user: "-x".into(),
            port: 22,
            path: String::new(),
            gate: false,
            live_at_top: false,
            public: None,
        },
        HostRef::Sftp {
            id: "h1".into(),
            host: "host".into(),
            user: "a@b".into(),
            port: 22,
            path: String::new(),
            gate: false,
            live_at_top: false,
            public: None,
        },
        HostRef::Sftp {
            id: "h1".into(),
            host: "host".into(),
            user: "me".into(),
            port: 0,
            path: String::new(),
            gate: false,
            live_at_top: false,
            public: None,
        },
        HostRef::Sftp {
            id: "h1".into(),
            host: "host".into(),
            user: "me".into(),
            port: 22,
            path: "-bad".into(),
            gate: false,
            live_at_top: false,
            public: None,
        },
        HostRef::Sftp {
            id: "h1".into(),
            host: "host".into(),
            user: "me".into(),
            port: 22,
            path: "a\nb".into(),
            gate: false,
            live_at_top: false,
            public: None,
        },
        HostRef::Sftp {
            id: "h1".into(),
            host: "host".into(),
            user: "me".into(),
            port: 22,
            path: "../up".into(),
            gate: false,
            live_at_top: false,
            public: None,
        },
    ];
    for h in &bad {
        assert!(Sftp::new(h).is_err(), "{h:?}");
        assert!(webcraft_model::host_ref_ok(h).is_err(), "{h:?}");
    }
    assert_eq!(fake.runs(), 0);
    // A base folder with a pattern in it is refused when it is used, and still nothing runs.
    let mut sftp = fake.sftp(&host("www/*"));
    assert!(sftp.put("a.html", b"x").is_err());
    assert_eq!(fake.runs(), 0, "a refused path never reaches sftp");
}

#[test]
fn putting_files_makes_folders_puts_to_a_temporary_name_and_renames() {
    let fake = Fake::new("put");
    let mut sftp = fake.sftp(&host("/srv/www/site"));
    sftp.put_many(&[("index.html".into(), b"<h1>a</h1>".to_vec()), ("css/it's b.css".into(), b"h1{}".to_vec())]).expect("put");
    assert_eq!(fake.runs(), 1, "all the files go in one run");
    let batch = fake.batch(1);
    assert_eq!(
        batch[..4],
        ["-mkdir \"/srv\"", "-mkdir \"/srv/www\"", "-mkdir \"/srv/www/site\"", "-mkdir \"/srv/www/site/css\""],
        "folders, shallowest first, each allowed to exist already"
    );
    let rest = &batch[4..];
    assert_eq!(rest.len(), 4, "{rest:?}");
    assert!(rest[0].starts_with("put f0 \"/srv/www/site/index.html.webcraft-tmp-"), "{}", rest[0]);
    assert!(
        rest[1].starts_with("rename \"/srv/www/site/index.html.webcraft-tmp-") && rest[1].ends_with("\" \"/srv/www/site/index.html\""),
        "{}",
        rest[1]
    );
    assert!(rest[2].starts_with("put f1 \"/srv/www/site/css/it's b.css.webcraft-tmp-"), "{}", rest[2]);
    assert!(rest[3].ends_with("\" \"/srv/www/site/css/it's b.css\""), "{}", rest[3]);
    // The files sftp reads are in a private folder of their own, never a path from the site.
    let cwd = fs::read_to_string(fake.dir.join("cwd-1")).unwrap_or_default();
    assert!(cwd.trim().contains("webcraft-sftp-"), "{cwd}");
    assert!(!Path::new(cwd.trim()).exists(), "and it is removed afterwards");
    // A second put doesn't make the same folders again.
    sftp.put("index.html", b"x").expect("put again");
    assert!(!fake.batch(2).iter().any(|l| l.contains("mkdir")), "{:?}", fake.batch(2));
    // Pattern characters in a name are refused, and nothing runs.
    let runs = fake.runs();
    for bad in ["a*.html", "a?.html", "[id].html", "{a,b}.html", "a\\b.html", "x\ny.html"] {
        assert!(sftp.put(bad, b"x").is_err(), "{bad:?}");
    }
    assert_eq!(fake.runs(), runs);
    // Deleting is one run of `-rm`, which doesn't stop at a file that is already gone.
    sftp.delete_many(&["old.html".into(), "a/b.html".into()]).expect("delete");
    assert_eq!(fake.batch(fake.runs()), ["-rm \"/srv/www/site/old.html\"", "-rm \"/srv/www/site/a/b.html\""]);
}

#[test]
fn a_relative_base_and_the_login_folder() {
    let fake = Fake::new("rel");
    let mut sftp = fake.sftp(&host(""));
    sftp.put("a.html", b"x").expect("put");
    let batch = fake.batch(1);
    assert!(batch.iter().all(|l| l.contains("\"./a.html")), "{batch:?}");
    assert!(!batch.iter().any(|l| l.contains("mkdir")), "no folder to make in the login folder: {batch:?}");
}

#[test]
fn a_missing_sftp_program_is_said_plainly() {
    let empty = std::env::temp_dir().join(format!("webcraft-no-sftp-{}", std::process::id()));
    fs::create_dir_all(&empty).expect("mkdir");
    let mut sftp = Sftp::new(&host("www")).expect("settings").with_search_path(empty.clone().into_os_string());
    let err = sftp.put("a.html", b"x").expect_err("no program");
    assert!(err.sentence().contains("no sftp program") && err.sentence().contains("OpenSSH"), "{err}");
    let _ = fs::remove_dir_all(&empty);
}

#[test]
fn an_unknown_host_is_refused_with_the_line_to_run_in_a_terminal() {
    let fake = Fake::new("hostkey");
    fake.put("fail", "No ED25519 host key is known for web.example.test and you have requested strict checking.\nHost key verification failed.\nConnection closed.\n");
    fake.put("fail-code", "255");
    let mut sftp = fake.sftp(&host("www"));
    let err = sftp.put("a.html", b"x").expect_err("unknown host");
    assert!(err.sentence().contains("ssh -p 2222 me@web.example.test"), "{err}");
    assert!(err.sentence().contains("Connect once in a terminal"), "{err}");
    // On the usual port the line has no -p.
    let mut default_port = HostRef::Sftp {
        id: "h1".into(),
        host: "web.example.test".into(),
        user: "me".into(),
        port: 22,
        path: String::new(),
        gate: false,
        live_at_top: false,
        public: None,
    };
    let mut sftp = fake.sftp(&default_port);
    let err = sftp.exists("a").expect_err("unknown host");
    assert!(err.sentence().contains("ssh me@web.example.test") && !err.sentence().contains("-p "), "{err}");
    if let HostRef::Sftp { port, .. } = &mut default_port {
        *port = 22;
    }
}

#[test]
fn a_refused_sign_in_points_at_the_persons_own_ssh() {
    let fake = Fake::new("denied");
    fake.put("fail", "me@web.example.test: Permission denied (publickey).\nConnection closed.\n");
    fake.put("fail-code", "255");
    let err = fake.sftp(&host("www")).put("a.html", b"x").expect_err("denied");
    assert!(err.sentence().contains("your own SSH keys") && err.sentence().contains("ssh -p 2222 me@web.example.test"), "{err}");
}

#[test]
fn any_other_failure_is_quoted_cleaned_and_short() {
    let fake = Fake::new("other");
    fake.put("fail", &format!("Couldn't resolve\u{7} web.example.test {}\n", "x".repeat(1000)));
    let err = fake.sftp(&host("www")).put("a.html", b"x").expect_err("failed");
    assert!(err.sentence().starts_with("sftp couldn't put the files: "), "{err}");
    assert!(err.sentence().chars().count() < 400 && !err.sentence().contains('\u{7}'), "{err}");
}

#[test]
fn a_stuck_sftp_is_stopped() {
    let fake = Fake::new("sleep");
    fake.put("sleep", "30");
    let mut sftp = fake.sftp(&host("www")).with_limit(std::time::Duration::from_millis(100));
    let started = std::time::Instant::now();
    let err = sftp.exists("a").expect_err("stopped");
    assert!(err.sentence().contains("didn't finish"), "{err}");
    assert!(started.elapsed() < std::time::Duration::from_secs(10));
}

#[test]
fn a_listing_is_read_folder_by_folder() {
    let fake = Fake::new("ls");
    fake.put(
        "ls-1",
        "drwxr-xr-x    2 me  me  4096 Nov 30 12:00 www/site/.\n\
         drwxr-xr-x    5 me  me  4096 Nov 30 12:00 www/site/..\n\
         -rw-r--r--    1 me  me    12 Nov 30 12:00 www/site/index.html\n\
         -rw-r--r--    1 me  me     0 Nov 30 12:00 www/site/.hidden\n\
         drwxr-xr-x    2 me  me  4096 Nov 30 12:00 www/site/sub dir\n\
         lrwxrwxrwx    1 me  me     5 Nov 30 12:00 www/site/linked\n\
         -rw-r--r--    1 me  me    20 Nov 30 12:00 www/site/we\u{7}ird.html\n",
    );
    fake.put(
        "ls-2-1",
        "-rw-r--r--    1 me  me   99 Nov 30 12:00 www/site/sub dir/two words.txt\n\
         -rw-r--r--    1 me  me    7 Nov 30 12:00 elsewhere/escape.txt\n",
    );
    let mut sftp = fake.sftp(&host("www/site"));
    let listed = sftp.list("").expect("list");
    let got: Vec<(&str, Option<u64>, bool)> = listed.iter().map(|l| (l.path.as_str(), l.size, l.link)).collect();
    assert_eq!(
        got,
        vec![(".hidden", Some(0), false), ("index.html", Some(12), false), ("linked", Some(5), true), ("sub dir/two words.txt", Some(99), false)],
        "dotfiles are listed, a link is marked, . and .. and names with control characters or from elsewhere are not entries"
    );
    assert_eq!(fake.runs(), 2, "one run per depth, not per folder");
    assert_eq!(fake.batch(1), ["ls -la \"www/site\""]);
    assert_eq!(fake.batch(2), ["-ls -la \"www/site/sub dir\""]);

    // A folder that isn't there lists nothing.
    let fake = Fake::new("ls-none");
    assert!(fake.sftp(&host("www/site")).list("drafts").expect("none").is_empty());
}

#[test]
fn files_come_back_through_get_and_a_missing_one_is_none() {
    let fake = Fake::new("get");
    fake.put("getdata", "{\"a\":1}");
    let mut sftp = fake.sftp(&host("www"));
    let got = sftp.get_many(&["notes/a.json".into(), "notes/b.json".into()]).expect("get");
    assert_eq!(got, vec![Some(b"{\"a\":1}".to_vec()), Some(b"{\"a\":1}".to_vec())]);
    assert_eq!(fake.batch(1), ["-get \"www/notes/a.json\" f0", "-get \"www/notes/b.json\" f1"]);
    let fake = Fake::new("get-none");
    assert_eq!(fake.sftp(&host("www")).get("x.json").expect("none"), None);
}

#[test]
fn a_host_over_sftp_is_marked_by_its_marker_before_anything_else_is_written() {
    let fake = Fake::new("marker");
    // The fake has no marker to give: opening is refused, and the only thing run was a read.
    let sftp = fake.sftp(&host("www"));
    assert!(FilesHost::open_store(sftp, Layout::for_remote(false), "h1").is_err());
    assert_eq!(fake.runs(), 1);
    assert!(fake.batch(1)[0].starts_with("-get \"www/.webcraft-host\""), "{:?}", fake.batch(1));
    let _ = OsString::new();
}

// ---------------------------------------------------------------------------------------------------------------------
// The real `sftp`, talking to a local `sftp-server` through `sftp -D`: no network and no SSH, so nothing leaves this computer.

fn local_server() -> Option<PathBuf> {
    ["/usr/lib/openssh/sftp-server", "/usr/libexec/openssh/sftp-server", "/usr/lib/ssh/sftp-server", "/usr/libexec/sftp-server"]
        .iter()
        .map(PathBuf::from)
        .find(|p| p.exists())
}

fn file(path: &str, contents: &str) -> OutFile {
    OutFile { path: path.to_owned(), contents: contents.to_owned() }
}

#[test]
#[ignore = "needs the system sftp and sftp-server; talks to nothing but a local process"]
fn the_real_sftp_publishes_a_site_to_a_local_server() {
    let Some(server) = local_server() else {
        eprintln!("skipped: no sftp-server on this computer");
        return;
    };
    let root = std::env::temp_dir().join(format!("webcraft-real-sftp-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).expect("mkdir");
    fs::write(root.join("theirs.txt"), "not WebCraft's").expect("theirs");
    let remote = root.display().to_string();
    let make = |top: bool| {
        let h = HostRef::Sftp {
            id: "h1".into(),
            host: "localhost".into(),
            user: "me".into(),
            port: 22,
            path: remote.clone(),
            gate: false,
            live_at_top: top,
            public: None,
        };
        Sftp::new(&h).expect("settings").with_local_server(server.clone().into_os_string())
    };
    for top in [false, true] {
        let mut host = FilesHost::claim_store(make(top), Layout::for_remote(top), "h1").expect("claim");
        assert!(host.test().expect("test").contains("can be used"));
        let build = DraftBuild {
            live: vec![file("index.html", "<h1>one</h1>"), file("css/it's a \"quote\".css", "h1{}")],
            review: vec![file("index.html", "<h1>one</h1><script src=\"r.js\"></script>"), file("r.js", "//")],
            ..DraftBuild::default()
        };
        let one = host.draft(&build).expect("draft");
        host.promote(&one.id).expect("promote");
        let live = if top { root.clone() } else { root.join("live") };
        assert_eq!(fs::read_to_string(live.join("index.html")).expect("index"), "<h1>one</h1>");
        assert_eq!(fs::read_to_string(live.join("css/it's a \"quote\".css")).expect("quote name"), "h1{}");
        assert_eq!(fs::read_to_string(root.join("theirs.txt")).expect("theirs"), "not WebCraft's");
        let mut build2 = build.clone();
        build2.live.retain(|f| !f.path.starts_with("css"));
        let two = host.draft(&build2).expect("draft 2");
        host.promote(&two.id).expect("promote 2");
        assert!(!live.join("css/it's a \"quote\".css").exists(), "removed");
        host.restore("1").expect("restore");
        assert!(live.join("css/it's a \"quote\".css").exists(), "put back");
        assert!(host.versions().expect("versions").iter().any(|v| v.id == "1" && v.live));
        assert_eq!(fs::read_to_string(root.join("theirs.txt")).expect("theirs"), "not WebCraft's");
        let names: Vec<String> = fs::read_dir(&root).expect("ls").flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        assert!(!names.iter().any(|n| n.contains("webcraft-tmp")), "no temporary file is left: {names:?}");
        let _ = fs::remove_dir_all(root.join("live"));
        let _ = fs::remove_dir_all(root.join("_webcraft"));
        let _ = fs::remove_dir_all(root.join("drafts"));
        let _ = fs::remove_dir_all(root.join("staged"));
        let _ = fs::remove_dir_all(root.join("versions"));
        let _ = fs::remove_file(root.join("versions.json"));
        let _ = fs::remove_file(root.join(".webcraft-host"));
        for leftover in ["index.html", "css"] {
            let _ = fs::remove_file(root.join(leftover));
            let _ = fs::remove_dir_all(root.join(leftover));
        }
    }
    let _ = fs::remove_dir_all(&root);
}
