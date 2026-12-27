//! The key of one order and what is opened with it, by GnuPG, which the person has on their machine. WebCraft has code of its own that opens sealed
//! text, and it runs only on the offline machine (`docs/design.md` §28): nothing that is ever online may hold it, and this is. So the program
//! does it, in a folder made for the moment, and the person's own keys are never in reach.

use std::io::Write as _;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use super::{make_folder, wallet, write_private};

pub struct Gnupg {
    home: PathBuf,
}

impl Drop for Gnupg {
    fn drop(&mut self) {
        // It leaves a program running that holds keys, for the next call. There is none.
        let _ = Command::new("gpgconf").arg("--homedir").arg(&self.home).args(["--kill", "all"]).stderr(Stdio::null()).status();
        let _ = std::fs::remove_dir_all(&self.home);
    }
}

impl Gnupg {
    pub fn new() -> Result<Gnupg, String> {
        // Short, since the path of its socket has little room.
        let home = std::env::temp_dir().join(format!("wc-{}", wallet::random()?));
        make_folder(&home)?;
        Ok(Gnupg { home })
    }

    /// What it writes when it is asked `args`, with `password` for the key.
    fn ask(&self, password: &str, args: &[&str]) -> Result<String, String> {
        let mut child = Command::new("gpg")
            .arg("--homedir")
            .arg(&self.home)
            .args(["--batch", "--yes", "--no-tty", "--quiet", "--pinentry-mode", "loopback", "--passphrase-fd", "0", "--armor"])
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| {
                format!("could not start gpg, GnuPG's program, which opens what the other two seal: {e}. Without it all three start with `--by-hand`")
            })?;
        if let Some(mut to) = child.stdin.take() {
            let _ = to.write_all(password.as_bytes());
        }
        let done = child.wait_with_output().map_err(|e| format!("gpg: {e}"))?;
        if !done.status.success() {
            return Err("GnuPG refused".to_owned());
        }
        String::from_utf8(done.stdout).map_err(|_| "GnuPG wrote something that isn't text".to_owned())
    }

    /// A new key's secret half, protected by `password`, and its public half.
    pub fn make_key(&self, password: &str) -> Result<(String, String), String> {
        self.ask(password, &["--quick-generate-key", "An order", "ed25519", "cert", "never"])?;
        let listed = self.ask(password, &["--with-colons", "--list-secret-keys"])?;
        let name = listed.lines().find_map(|l| l.strip_prefix("fpr:")).and_then(|l| l.split(':').find(|p| !p.is_empty()));
        self.ask(password, &["--quick-add-key", name.ok_or("GnuPG made no key")?, "cv25519", "encr", "never"])?;
        Ok((self.ask(password, &["--export-secret-keys"])?, self.ask(password, &["--export"])?))
    }

    /// What `sealed` says, opened with `secret`.
    pub fn open(&self, secret: &str, password: &str, sealed: &str) -> Result<String, String> {
        let (key, message) = (self.home.join("key"), self.home.join("message"));
        write_private(&key, secret)?;
        write_private(&message, sealed)?;
        self.ask(password, &["--import", &key.to_string_lossy()])?;
        self.ask(password, &["--max-output", "100000", "--decrypt", &message.to_string_lossy()])
            .map_err(|_| "one of the messages can't be opened: it was sealed to another key, or changed on the way".to_owned())
    }
}
