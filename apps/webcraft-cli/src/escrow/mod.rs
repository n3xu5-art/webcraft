//! `webcraft-cli escrow` (WC-40f, `docs/design.md` §41.8): one person's side of a marketplace's escrow, on their own machine. It types to
//! Monero's own wallet what the sample's page says to type, keeps what has to be kept, and refuses what gets money stuck or sends it to someone
//! else. It never speaks to the marketplace: people carry the text, so a site that lies can't ask it for anything.
//!
//! **A step is made in a copy of the one before, and takes its place whole.** So a message that is wrong or a machine that stops costs nothing:
//! the step before is still there. Test networks only.

mod wallet;

use std::fs;
use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use base64::Engine as _;
use clap::ValueEnum;
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};

use crate::EscrowAction;
use wallet::Wallet;

/// The rounds of messages from all three, and the exchange that ends them.
const LAST: u8 = 4;
/// What the helper's own texts begin with: the key that the others seal to, and a first message that is sealed. Base64 follows.
const KEY: &str = "WebcraftKey";
const SEALED: &str = "WebcraftSealed";
/// What each text of Monero's wallets begins with.
const LETTER: &str = "MultisigxV";
const EXPORT: &[u8] = b"Monero multisig export";
const PAYMENT: &[u8] = b"Monero multisig unsigned tx set";
/// The longest file of messages that is read, and the longest text that is printed: a terminal cuts a long line that is pasted.
const MAX_FILE: u64 = 16 * 1024 * 1024;
const MAX_PRINTED: usize = 1500;
/// A coin is this many of its smallest unit.
const COIN: u64 = 1_000_000_000_000;

#[derive(Clone, Copy, PartialEq, Eq, Debug, ValueEnum)]
pub enum Network {
    /// Monero's public network for trying things
    Stagenet,
    /// Its other one, for its own developers
    Testnet,
    /// A chain of your own on this machine, for tests
    Private,
}

/// One order's folder, and what it says about itself.
pub struct Order {
    folder: PathBuf,
    network: Network,
    node: String,
    /// The wallet's. It stands beside the wallet, since a lost password loses a key as surely as a lost file, and one key pays nobody.
    password: String,
    /// Whether the first message is sealed to the other two, so that whoever carries it can't work out what the wallet holds.
    sealed: bool,
}

/// Whom the money goes to, and how much of each hundred.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Share {
    address: String,
    percent: u64,
}

/// `--to ADDRESS` for all of it, or `--to ADDRESS=60` for sixty of each hundred.
pub fn share(text: &str) -> Result<Share, String> {
    let (address, percent) = match text.split_once('=') {
        None => (text, Some(100)),
        Some((address, n)) => (address, n.parse().ok().filter(|n| (1..100).contains(n))),
    };
    let percent = percent.ok_or("after the = goes a whole number from 1 to 99: how much of each hundred")?;
    if address.len() < 95 || !address.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err("that isn't a Monero address".to_owned());
    }
    Ok(Share { address: address.to_owned(), percent })
}

fn say(text: &str) -> Result<(), String> {
    let mut out = std::io::stdout().lock();
    writeln!(out, "{text}").and_then(|()| out.flush()).map_err(|e| format!("could not print: {e}"))
}

fn trouble(path: &Path) -> impl Fn(std::io::Error) -> String {
    let path = path.display().to_string();
    move |e| format!("{path}: {e}")
}

/// Writes a file that only this person can read, whole or not at all.
fn write_private(path: &Path, text: &str) -> Result<(), String> {
    let new = path.with_extension("new");
    let _ = fs::remove_file(&new);
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(&new).map_err(trouble(&new))?;
    file.write_all(text.as_bytes()).and_then(|()| file.sync_all()).map_err(trouble(&new))?;
    fs::rename(&new, path).map_err(trouble(path))
}

fn make_folder(path: &Path) -> Result<(), String> {
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(path).map_err(trouble(path))
}

/// An empty folder to make something in, whatever a stopped try left there.
fn fresh(path: &Path) -> Result<(), String> {
    if path.exists() {
        fs::remove_dir_all(path).map_err(trouble(path))?;
    }
    make_folder(path)
}

fn coins(amount: u64) -> String {
    let text = format!("{}.{:012}", amount / COIN, amount % COIN);
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

fn number(value: &Value, field: &str) -> u64 {
    value.get(field).and_then(Value::as_u64).unwrap_or(0)
}

fn list<'a>(value: &'a Value, field: &str) -> &'a [Value] {
    value.get(field).and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default()
}

fn words_of(value: &Value, field: &str) -> String {
    value.get(field).and_then(Value::as_str).unwrap_or_default().to_owned()
}

/// Every word of the files given (`-` is what comes in). A file may be the whole of an order's page, copied: what isn't one of the wallets'
/// texts is passed over.
fn read_words(files: &[PathBuf]) -> Result<Vec<String>, String> {
    let mut words: Vec<String> = Vec::new();
    for file in files {
        let mut bytes = Vec::new();
        let read = |from: &mut dyn std::io::Read, to: &mut Vec<u8>| from.take(MAX_FILE + 1).read_to_end(to);
        let size = match file.as_os_str() == "-" {
            true => read(&mut std::io::stdin().lock(), &mut bytes),
            false => fs::File::open(file).and_then(|mut f| read(&mut f, &mut bytes)),
        };
        if size.map_err(trouble(file))? as u64 > MAX_FILE {
            return Err(format!("{} is too long to be messages", file.display()));
        }
        for word in String::from_utf8_lossy(&bytes).split_whitespace() {
            if !words.iter().any(|w| w == word) {
                words.push(word.to_owned());
            }
        }
    }
    Ok(words)
}

/// The words that are what a wallet writes of one kind, as hex. Monero's wallet program writes hex and its command-line wallet a file, which the
/// sample has people turn into base64.
fn of_kind(words: &[String], kind: &[u8]) -> Vec<String> {
    let hex = |b: &[u8]| -> String { b.iter().map(|b| format!("{b:02x}")).collect() };
    let start = hex(kind);
    let mut found: Vec<String> = Vec::new();
    for word in words.iter().filter(|w| w.len() >= 100) {
        let one = match word.to_ascii_lowercase() {
            w if w.starts_with(&start) && w.bytes().all(|b| b.is_ascii_hexdigit()) => Some(w),
            _ => base64::engine::general_purpose::STANDARD.decode(word).ok().filter(|b| b.starts_with(kind)).map(|b| hex(&b)),
        };
        found.extend(one.filter(|w| !found.contains(w)));
    }
    found
}

/// Hex as the base64 that the sample has people leave, so that someone with the command-line wallet can turn it back into a file.
fn for_the_page(hex: &str) -> String {
    let byte = |at: usize| hex.get(at..at + 2).and_then(|pair| u8::from_str_radix(pair, 16).ok());
    base64::engine::general_purpose::STANDARD.encode((0..hex.len()).step_by(2).map_while(byte).collect::<Vec<u8>>())
}

fn only(mut found: Vec<String>, what: &str) -> Result<String, String> {
    match found.len() {
        1 => found.pop().ok_or_else(String::new),
        0 => Err(format!("there is no {what} in what you gave")),
        n => Err(format!("there are {n} of these: {what}. Leave only the newest one")),
    }
}

/// How much of `holds` the people of a shared payment get between them. Monero's wallet can take its fee from what is paid only when all of it goes to
/// one, so a two-hundredth is held back for it, and what the fee leaves of that goes back to the order's wallet.
fn shared(holds: u64) -> u64 {
    holds - holds / 200
}

fn part(of: u64, percent: u64) -> u64 {
    u64::try_from(u128::from(of) * u128::from(percent) / 100).unwrap_or(u64::MAX)
}

/// A text of several lines as the one word that the page takes, and back.
fn wrapped(kind: &str, text: &str) -> String {
    format!("{kind}{}", base64::engine::general_purpose::STANDARD.encode(text))
}

fn unwrapped(words: &[String], kind: &str) -> Vec<String> {
    let open = |w: &String| String::from_utf8(base64::engine::general_purpose::STANDARD.decode(w.strip_prefix(kind)?).ok()?).ok();
    words.iter().filter_map(open).collect()
}

/// What a payment has to be for this person to sign it: the whole of the order's money, to the people named here and nobody else.
fn judge(what: &Value, holds: u64, to: &[Share], order: &str) -> Result<(), String> {
    let [one] = list(what, "desc") else {
        return Err("it is more than one payment, or none. An order is paid out in one".to_owned());
    };
    let (put_in, fee, back) = (number(one, "amount_in"), number(one, "fee"), number(one, "change_amount"));
    let held = if to.len() > 1 { holds - shared(holds) } else { 0 };
    if number(one, "unlock_time") != 0 {
        return Err("it locks the money for whoever gets it".to_owned());
    }
    if put_in != holds || back > held || (back > 0 && words_of(one, "change_address") != order) {
        return Err(format!("it doesn't pay out all of it: the order's wallet holds {} and this pays from {}", coins(holds), coins(put_in)));
    }
    if fee > holds / 20 {
        return Err(format!("the network's fee is {}, more than a twentieth of the money", coins(fee)));
    }
    let paid = list(one, "recipients");
    for share in to {
        let amount = paid.iter().filter(|r| words_of(r, "address") == share.address).map(|r| number(r, "amount")).sum::<u64>();
        // One person gets everything but the fee, and several their parts of what isn't held back for it.
        let due = if held > 0 { part(shared(holds), share.percent) } else { holds - fee };
        if amount != due {
            return Err(format!("it pays {} to {}, and what you said comes to {}", coins(amount), share.address, coins(due)));
        }
    }
    if paid.len() != to.len() {
        return Err("it also pays someone you didn't name".to_owned());
    }
    Ok(())
}

fn told(what: &Value) -> String {
    let mut lines = Vec::new();
    for one in list(what, "desc") {
        lines.push(format!("It takes {} test Monero out of the order's wallet:", coins(number(one, "amount_in"))));
        lines.extend(list(one, "recipients").iter().map(|r| format!("  {} to {}", coins(number(r, "amount")), words_of(r, "address"))));
        match number(one, "change_amount") {
            0 => {}
            n => lines.push(format!("  {} back to {}", coins(n), words_of(one, "change_address"))),
        }
        lines.push(format!("  {} to the network, as its fee", coins(number(one, "fee"))));
    }
    lines.join("\n")
}

impl Order {
    fn open(folder: &Path) -> Result<Order, String> {
        let about = folder.join("order.json");
        let text =
            fs::read_to_string(&about).map_err(|e| format!("{} isn't an order's folder ({e}): make one with `escrow start`", folder.display()))?;
        let read = || -> Option<Order> {
            let about: Value = serde_json::from_str(&text).ok()?;
            Some(Order {
                folder: fs::canonicalize(folder).ok()?,
                network: Network::from_str(about.get("network")?.as_str()?, false).ok()?,
                node: about.get("node")?.as_str()?.to_owned(),
                password: about.get("password")?.as_str()?.to_owned(),
                sealed: about.get("sealed").and_then(Value::as_bool).unwrap_or(false),
            })
        };
        read().ok_or_else(|| format!("{} can't be read", about.display()))
    }

    fn step(&self, n: u8) -> PathBuf {
        self.folder.join(format!("step-{n}"))
    }

    fn keep(&self) -> PathBuf {
        self.folder.join("keep")
    }

    /// A file of the sealing: `seal.asc` is this order's own secret key and `seal.pub` its public half, `code.txt` what stands for all three,
    /// and `sealed.txt` the first message as the other two get it.
    fn sealing(&self, name: &str) -> Option<String> {
        fs::read_to_string(self.folder.join(name)).ok()
    }

    /// What the mediator's and the seller's usual wallets sign: the address, and under it what stands for the three keys that the first
    /// messages were sealed to. A site that put a key of its own in one's place gives someone another code, and their check fails.
    fn to_be_signed(&self) -> Option<String> {
        let address = self.kept("address.txt")?;
        if !self.sealed { Some(address) } else { Some(format!("{address}\n{}", self.sealing("code.txt")?)) }
    }

    /// Seals the first message to the other two, once their keys are here.
    fn seal(&self, words: &[String]) -> Result<(), String> {
        let mine = self.sealing("seal.pub").ok_or("this folder has lost its own key")?;
        let theirs: Vec<String> = unwrapped(words, KEY).into_iter().filter(|k| *k != mine).collect();
        if theirs.len() != 2 {
            return Err(format!(
                "this needs the key of each of the other two, and there are {} in what you gave. If one of them types by hand, start again with `--by-hand`",
                theirs.len()
            ));
        }
        let read =
            |keys: &str| webcraft_seal::Recipients::parse(keys.as_bytes()).map_err(|why| format!("one of the keys can't be used: the file {why}"));
        let now = chrono::Utc::now().timestamp();
        let sealed = read(&theirs.join("\n"))?.seal(&self.letter(1)?, now).map_err(|_| "the message couldn't be sealed to those keys".to_owned())?;
        let all = read(&format!("{mine}\n{}", theirs.join("\n")))?;
        let mut names: Vec<&str> = all.keys().iter().map(|k| k.fingerprint()).collect();
        names.sort_unstable();
        write_private(&self.folder.join("code.txt"), &wallet::hex(&Sha256::digest(names.join("\n").as_bytes())))?;
        write_private(&self.folder.join("sealed.txt"), &wrapped(SEALED, &sealed))
    }

    /// The other two's first messages, opened.
    fn unseal(&self, words: &[String]) -> Result<Vec<String>, String> {
        let mine = self.sealing("sealed.txt").unwrap_or_default();
        let others: Vec<String> = words.iter().filter(|w| **w != mine).cloned().collect();
        if others.iter().any(|w| w.starts_with(LETTER)) {
            return Err("one of the others left a first message that isn't sealed. Either all three use the helper this way, or all start again with `--by-hand`".to_owned());
        }
        let secret = webcraft_offline::read_secret(&self.sealing("seal.asc").unwrap_or_default(), &self.password).map_err(|e| e.to_string())?;
        let open = |sealed: String| webcraft_offline::open(&secret, &self.password, sealed.as_bytes()).map_err(|e| e.to_string());
        unwrapped(&others, SEALED).into_iter().map(open).collect()
    }

    fn kept(&self, name: &str) -> Option<String> {
        fs::read_to_string(self.keep().join(name)).ok()
    }

    /// The last step that was finished; there is always a first.
    fn at(&self) -> u8 {
        (1..=LAST).rev().find(|n| self.step(*n).is_dir()).unwrap_or(0)
    }

    fn letter(&self, n: u8) -> Result<String, String> {
        let path = self.step(n).join("message.txt");
        fs::read_to_string(&path).map_err(trouble(&path))
    }

    /// The finished wallet, opened from the copy that is kept.
    fn finished(&self) -> Result<Wallet, String> {
        if !self.keep().is_dir() {
            return Err("this order's wallet isn't finished yet: see `escrow show`".to_owned());
        }
        Wallet::start(self, &self.keep(), "open_wallet")
    }

    /// Prints what the other two need, when it is short enough to copy from here, and leaves it in a file either way.
    fn leave(&self, why: &str, text: &str) -> Result<(), String> {
        let file = self.folder.join("to-leave.txt");
        write_private(&file, text)?;
        say(&format!("{why} It is the only thing in this file:\n  {}", file.display()))?;
        if text.len() <= MAX_PRINTED { say(&format!("\n{text}\n")) } else { Ok(()) }
    }

    /// Makes step `n` in a copy of the step before, and puts it in place when all of it worked.
    fn make(&self, n: u8, how: &str, work: impl FnOnce(&Wallet) -> Result<String, String>) -> Result<String, String> {
        let new = self.folder.join("making");
        fresh(&new)?;
        if n > 1 {
            for file in [wallet::FILE.to_owned(), format!("{}.keys", wallet::FILE)] {
                fs::copy(self.step(n - 1).join(&file), new.join(&file)).map_err(trouble(&self.step(n - 1)))?;
            }
        }
        let wallet = Wallet::start(self, &new, how)?;
        let letter = work(&wallet)?;
        wallet.close()?;
        write_private(&new.join("message.txt"), &letter)?;
        fs::rename(&new, self.step(n)).map_err(trouble(&new))?;
        Ok(letter)
    }

    /// Copies the finished wallet's keys to where they are kept, opens the copy, and sees that it has the same address. From then on the copy is
    /// the wallet: it never saw what was sent to the address that wallets show too early (§41.3, rows 2 and 9).
    fn keep_copy(&self) -> Result<(), String> {
        let (new, keys) = (self.folder.join("keeping"), format!("{}.keys", wallet::FILE));
        fresh(&new)?;
        fs::copy(self.step(LAST).join(&keys), new.join(&keys)).map_err(trouble(&new))?;
        let finished = |w: &Wallet| -> Result<String, String> {
            let is = w.ask("is_multisig", json!({}))?;
            if is.get("ready") != Some(&Value::Bool(true)) || (number(&is, "threshold"), number(&is, "total")) != (2, 3) {
                return Err("this wallet isn't one that takes two of three: start the order again".to_owned());
            }
            w.address()
        };
        let copy = Wallet::start(self, &new, "open_wallet")?;
        let address = finished(&copy)?;
        // Only a finished wallet can write this, so the site asks for it as proof.
        write_private(&new.join("proof.txt"), &copy.text("export_multisig_info", json!({}), "info")?)?;
        copy.close()?;
        write_private(&new.join("address.txt"), &address)?;
        fs::rename(&new, self.keep()).map_err(trouble(&new))?;
        write_private(&self.folder.join("to-sign.txt"), &self.to_be_signed().unwrap_or_default())
    }

    fn next(&self, files: &[PathBuf]) -> Result<(), String> {
        let at = self.at();
        if at < LAST {
            let mine = self.letter(at)?;
            let mut words = read_words(files)?;
            if self.sealed && at == 1 {
                if self.sealing("sealed.txt").is_none() {
                    self.seal(&words)?;
                    return self.show();
                }
                words = self.unseal(&words)?;
            }
            words.retain(|w| w.starts_with(LETTER) && *w != mine);
            if words.len() != 2 {
                return Err(format!("step {at} needs one message from each of the other two, and there are {} in what you gave", words.len()));
            }
            let method = if at == 1 { "make_multisig" } else { "exchange_multisig_keys" };
            let asked = json!({"multisig_info": words, "threshold": 2, "password": self.password});
            self.make(at + 1, "open_wallet", |w| {
                if at == 1 {
                    // The program forgets, when it stops after the first step, that this wallet may be a shared one. Asking again tells it, and
                    // the second step writes it down.
                    w.text("prepare_multisig", json!({"enable_multisig_experimental": true}), "multisig_info")?;
                }
                w.text(method, asked, "multisig_info")
            })
            .map_err(|e| format!("{e}\nNothing was changed. Both messages have to be from step {at}, and from the same two people as before"))?;
        }
        if self.at() == LAST && !self.keep().is_dir() {
            self.keep_copy()?;
        }
        self.show()
    }

    fn show(&self) -> Result<(), String> {
        let at = self.at();
        if at == 1 && self.sealed && self.sealing("sealed.txt").is_none() {
            say("Before the first step, the three of you swap keys, so that whoever runs the marketplace can't read what the wallet holds.")?;
            return self.leave("Leave your key for the other two on the order's page.", &wrapped(KEY, &self.sealing("seal.pub").unwrap_or_default()));
        }
        if at < LAST {
            say(&format!("Step {at} of {LAST}. The wallet isn't finished, and no address it might show is the order's."))?;
            return self.leave(
                "Leave this message for the other two on the order's page.",
                &self.sealing("sealed.txt").filter(|_| at == 1).map_or_else(|| self.letter(at), Ok)?,
            );
        }
        let address = self.kept("address.txt").ok_or("the wallet is made and not yet checked: run `escrow next` once more")?;
        say(&format!("The wallet is finished, and its copy opens. The order's address:\n\n{address}\n"))?;
        if let Some(number) = self.kept("paid.txt") {
            return say(&format!("You signed its payment and sent it: {number}"));
        }
        let wallet = self.finished()?;
        let came = money(&wallet)?;
        wallet.close()?;
        say(&came.words)?;
        if came.all > 0 {
            return Ok(());
        }
        say(&format!(
            "Keep the whole folder {} until the order is done, and put a copy of it somewhere else. If you sell or mediate, your usual wallet signs the address: type `sign {}` there.",
            self.folder.display(),
            self.folder.join("to-sign.txt").display()
        ))?;
        self.leave(
            "Leave the address, that signature and this proof on the order's page.",
            &for_the_page(&self.kept("proof.txt").unwrap_or_default()),
        )
    }

    fn check(&self, signer: &str, signature: &str) -> Result<(), String> {
        let signed = self.to_be_signed().ok_or("this order's wallet isn't finished yet")?;
        let wallet = self.finished()?;
        let answer = wallet.ask("verify", json!({"data": signed, "address": signer, "signature": signature}));
        wallet.close()?;
        if answer?.get("good") != Some(&Value::Bool(true)) {
            return Err(
                "that signature isn't good for this order's address. Don't pay: someone may have changed a message or a key on the way".to_owned()
            );
        }
        say(&format!(
            "Good: whoever has the wallet {signer} signed this order's address.\nIt says nothing of who that is. Compare it with the address they print somewhere that isn't the marketplace."
        ))
    }

    fn export(&self, again: bool) -> Result<(), String> {
        if let Some(number) = self.kept("paid.txt") {
            return Err(format!("this order's money is paid out: {number}"));
        }
        if let Some(text) = self.kept("export.txt").filter(|_| !again) {
            return self.leave("You wrote this before, and it still counts. Leave it for the one who signs with you.", &for_the_page(&text));
        }
        let wallet = self.finished()?;
        money(&wallet)?.ready()?;
        let text = wallet.text("export_multisig_info", json!({}), "info")?;
        // Whatever was signed with the one before is refused from here on, so it is not to be sent again.
        let _ = fs::remove_file(self.keep().join("signed.txt"));
        if let Some(before) = self.kept("export.txt") {
            // The page may go on showing it, and it isn't to be taken for the other one's.
            let old = self.kept("exports-before.txt").unwrap_or_default();
            write_private(&self.keep().join("exports-before.txt"), &format!("{old}{before}\n"))?;
        }
        write_private(&self.keep().join("export.txt"), &text)?;
        wallet.close()?;
        self.leave("Leave this for the one who signs with you.", &for_the_page(&text))
    }

    /// Reads what the other signer's wallet exported. Mine has to be out already, since a payment is made from both.
    fn hear(&self, wallet: &Wallet, words: &[String]) -> Result<(), String> {
        let mine = self.kept("export.txt").ok_or("first leave what your own wallet exports: `escrow export`")?;
        let old = self.kept("exports-before.txt").unwrap_or_default();
        let mut theirs = of_kind(words, EXPORT);
        theirs.retain(|w| *w != mine && !old.lines().any(|o| o == w));
        wallet.ask("import_multisig_info", json!({"info": [only(theirs, "text that the other one's wallet exported")?]})).map(drop)
    }

    fn pay(&self, files: &[PathBuf], to: &[Share]) -> Result<(), String> {
        whole(to)?;
        let wallet = self.finished()?;
        self.hear(&wallet, &read_words(files)?)?;
        let holds = money(&wallet)?.ready()?;
        let answer = match to {
            [one] => wallet.ask("sweep_all", json!({"address": one.address}))?,
            _ => {
                let parts: Vec<Value> = to.iter().map(|s| json!({"address": s.address, "amount": part(shared(holds), s.percent)})).collect();
                wallet.ask("transfer", json!({"destinations": parts}))?
            }
        };
        let payment = words_of(&answer, "multisig_txset");
        let what = wallet.ask("describe_transfer", json!({"multisig_txset": payment}))?;
        judge(&what, holds, to, &self.kept("address.txt").unwrap_or_default())?;
        wallet.close()?;
        say(&told(&what))?;
        self.leave("It has one signature of two, and nothing is paid yet. Leave it for the other one to sign.", &for_the_page(&payment))
    }

    fn sign(&self, files: &[PathBuf], to: &[Share]) -> Result<(), String> {
        if let Some(number) = self.kept("paid.txt") {
            return Err(format!("you signed this order's payment already, and it was sent: {number}. Nobody needs a second one"));
        }
        let wallet = self.finished()?;
        let send = |signed: &str| -> Result<(), String> {
            let sent = wallet.ask("submit_multisig", json!({"tx_data_hex": signed})).map_err(|e| {
                format!("{e}\nYou signed the payment, and the network didn't take it. Running this again sends the same one. If it says that something is stale, or spent, both of you start with `escrow export --again`")
            })?;
            let number = list(&sent, "tx_hash_list").iter().filter_map(Value::as_str).collect::<Vec<_>>().join(" ");
            write_private(&self.keep().join("paid.txt"), &number)?;
            say(&format!("Signed and sent. The payment's number: {number}"))
        };
        if let Some(signed) = self.kept("signed.txt") {
            say("You signed a payment for this order before. This sends that one, and signs nothing.")?;
            send(&signed)?;
            return wallet.close();
        }
        let words = read_words(files)?;
        self.hear(&wallet, &words)?;
        let holds = money(&wallet)?.ready()?;
        let payment = only(of_kind(&words, PAYMENT), "payment to sign")?;
        let what = wallet.ask("describe_transfer", json!({"multisig_txset": payment}))?;
        say(&told(&what))?;
        if to.is_empty() {
            wallet.close()?;
            return say(
                "Nothing was signed. If this is what you agreed on, run it again with `--to` and the address of whoever is to be paid. Take that address from the person, not from the marketplace.",
            );
        }
        whole(to)?;
        judge(&what, holds, to, &self.kept("address.txt").unwrap_or_default()).map_err(|why| format!("not signed: {why}"))?;
        let signed = wallet.text("sign_multisig", json!({"tx_data_hex": payment}), "tx_data_hex")?;
        write_private(&self.keep().join("signed.txt"), &signed)?;
        send(&signed)?;
        wallet.close()
    }
}

fn whole(to: &[Share]) -> Result<(), String> {
    let sum: u64 = to.iter().map(|s| s.percent).sum();
    let twice = to.iter().enumerate().any(|(i, a)| to.iter().skip(i + 1).any(|b| b.address == a.address));
    if sum == 100 && !twice {
        return Ok(());
    }
    Err("say whom the money goes to: `--to ADDRESS` for all of it, or each once with shares that make a hundred, as `--to ADDRESS=60 --to ADDRESS=40`".to_owned())
}

/// What came into an order's wallet.
struct Money {
    all: u64,
    free: u64,
    words: String,
}

impl Money {
    /// All of it, when all of it can be paid out now.
    fn ready(&self) -> Result<u64, String> {
        if self.all > 0 && self.all == self.free { Ok(self.all) } else { Err(self.words.clone()) }
    }
}

fn money(wallet: &Wallet) -> Result<Money, String> {
    wallet.ask("refresh", json!({})).map_err(|e| format!("{e}\nIs the node running, and is it on the right test network?"))?;
    let balance = wallet.ask("get_balance", json!({}))?;
    let (all, free) = (number(&balance, "balance"), number(&balance, "unlocked_balance"));
    let moves = wallet.ask("get_transfers", json!({"in": true, "out": false, "pool": true}))?;
    let came = [list(&moves, "in"), list(&moves, "pool")].concat();
    let mut lines: Vec<String> = came
        .iter()
        .map(|t| {
            let amount = coins(number(t, "amount"));
            let locked = number(t, "unlock_time");
            let state = match number(t, "confirmations") {
                _ if locked > 0 => {
                    format!("whoever sent it locked it, until {locked} (a block, or a time in seconds if it is very large). Don't say that it is in")
                }
                0 => "not in a block yet".to_owned(),
                n if n < 10 => format!("{n} of the 10 blocks it needs"),
                n => format!("{n} blocks deep"),
            };
            format!("{amount} test Monero came in payment {}: {state}.", words_of(t, "txid"))
        })
        .collect();
    if came.len() > 1 {
        lines.push("It came in more than one payment. That can still be paid out, all at once.".to_owned());
    }
    lines.push(match (all, free) {
        (0, _) => "There is no money in it yet.".to_owned(),
        (a, f) if a == f => format!("All {} of it can be paid out. If the other two did that already, this wallet doesn't know.", coins(a)),
        (a, f) => format!("{} of {} can be paid out now: wait for the rest, about 20 minutes after it came.", coins(f), coins(a)),
    });
    Ok(Money { all, free, words: lines.join("\n") })
}

fn start(folder: &Path, network: Network, node: Option<String>, sealed: bool) -> Result<(), String> {
    if folder.exists() {
        return Err(format!("{} is there already: each order needs a folder of its own", folder.display()));
    }
    let node = node.unwrap_or_else(|| format!("127.0.0.1:{}", if network == Network::Testnet { 28081 } else { 38081 }));
    let password = wallet::random()?;
    make_folder(folder)?;
    let name = network.to_possible_value().map(|v| v.get_name().to_owned()).unwrap_or_default();
    write_private(&folder.join("order.json"), &json!({"network": name, "node": node, "password": password, "sealed": sealed}).to_string())?;
    let order = Order::open(folder)?;
    if sealed {
        let key = webcraft_offline::make_key("An order", &password).map_err(|e| e.to_string())?;
        write_private(&folder.join("seal.asc"), &key.secret)?;
        write_private(&folder.join("seal.pub"), &key.public)?;
    }
    let made = order.make(1, "create_wallet", |w| w.text("prepare_multisig", json!({"enable_multisig_experimental": true}), "multisig_info"));
    if made.is_err() {
        // Nothing was made, so the same command can be typed again.
        let _ = fs::remove_dir_all(folder);
    }
    made?;
    order.show()
}

pub fn run(action: EscrowAction) -> Result<ExitCode, String> {
    match action {
        EscrowAction::Start { folder, network, node, by_hand } => start(&folder, network, node, !by_hand)?,
        EscrowAction::Next { folder, files } => Order::open(&folder)?.next(&files)?,
        EscrowAction::Show { folder } => Order::open(&folder)?.show()?,
        EscrowAction::Check { folder, signer, signature } => Order::open(&folder)?.check(&signer, &signature)?,
        EscrowAction::Export { folder, again } => Order::open(&folder)?.export(again)?,
        EscrowAction::Pay { folder, files, to } => Order::open(&folder)?.pay(&files, &to)?,
        EscrowAction::Sign { folder, files, to } => Order::open(&folder)?.sign(&files, &to)?,
    }
    Ok(ExitCode::SUCCESS)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn address(letter: char) -> String {
        std::iter::once('5').chain(std::iter::repeat_n(letter, 94)).collect()
    }

    /// What `describe_transfer` says of a payment of ten coins, `paid` of them to these addresses.
    fn payment(paid: &[(char, u64)], fee: u64) -> Value {
        let to: Vec<Value> = paid.iter().map(|(a, n)| json!({"address": address(*a), "amount": n})).collect();
        json!({"desc": [{"amount_in": 10 * COIN, "fee": fee, "unlock_time": 0, "change_amount": 0, "recipients": to}]})
    }

    #[test]
    fn only_a_payment_of_everything_to_the_people_named_is_signed() {
        let all = [share(&address('a')).expect("an address")];
        let shares = [format!("{}=60", address('a')), format!("{}=40", address('b'))].map(|s| share(&s).expect("a share"));
        let (ten, fee, order) = (10 * COIN, COIN / 1000, address('o'));
        let back = |mut what: Value, amount: u64, to: char| {
            what["desc"][0]["change_amount"] = json!(amount);
            what["desc"][0]["change_address"] = json!(address(to));
            what
        };
        let (sixty, forty) = (part(shared(ten), 60), part(shared(ten), 40));
        assert!(sixty > COIN * 59 / 10 && sixty + forty == shared(ten));
        let split = || payment(&[('a', sixty), ('b', forty)], fee);
        assert_eq!(judge(&payment(&[('a', ten - fee)], fee), ten, &all, &order), Ok(()));
        assert_eq!(judge(&back(split(), COIN / 20 - fee, 'o'), ten, &shares, &order), Ok(()));
        let mut locked = payment(&[('a', ten - fee)], fee);
        locked["desc"][0]["unlock_time"] = json!(9_000_000);
        let mut two = payment(&[('a', ten - fee)], fee);
        two["desc"] = json!([two["desc"][0], two["desc"][0]]);
        for (what, to, why) in [
            (payment(&[('x', ten - fee)], fee), &all[..], "it pays 0 to 5a"),
            (payment(&[('a', 9 * COIN), ('x', COIN - fee)], fee), &all, "it pays 9 to 5a"),
            (payment(&[('a', ten - fee), ('x', 0)], fee), &all, "someone you didn't name"),
            (payment(&[('a', ten - 2 * fee)], fee), &all, "it pays 9.998"),
            (payment(&[('a', forty), ('b', sixty)], fee), &shares, "what you said comes to"),
            (payment(&[('a', sixty), ('b', forty), ('x', 1)], fee), &shares, "someone you didn't name"),
            (back(split(), COIN / 20 - fee, 'x'), &shares, "doesn't pay out all of it"),
            (back(split(), COIN, 'o'), &shares, "doesn't pay out all of it"),
            (payment(&[('a', 9 * COIN)], COIN), &all, "more than a twentieth"),
            (locked, &all, "it locks the money"),
            (back(payment(&[('a', 9 * COIN - fee)], fee), COIN, 'o'), &all, "doesn't pay out all of it"),
            (two, &all, "more than one payment"),
            (json!({"desc": []}), &all, "more than one payment, or none"),
        ] {
            let said = judge(&what, ten, to, &order).expect_err(why);
            assert!(said.contains(why), "{said}");
        }
        // What came in later isn't in it.
        assert!(judge(&payment(&[('a', ten - fee)], fee), 11 * COIN, &all, &order).is_err());
    }

    #[test]
    fn shares_make_a_hundred_and_name_nobody_twice() {
        let s = |text: String| share(&text);
        assert_eq!(s(address('a')).map(|s| s.percent), Ok(100));
        for wrong in [
            format!("{}=0", address('a')),
            format!("{}=100", address('a')),
            format!("{}=-5", address('a')),
            "5abc".to_owned(),
            format!("{}<", address('a')),
        ] {
            assert!(s(wrong.clone()).is_err(), "{wrong}");
        }
        let two = |a: char, n: u64, b: char, m: u64| whole(&[Share { address: address(a), percent: n }, Share { address: address(b), percent: m }]);
        assert!(
            two('a', 60, 'b', 40).is_ok() && two('a', 60, 'b', 30).is_err() && two('a', 100, 'b', 100).is_err() && two('a', 60, 'a', 40).is_err()
        );
        assert!(whole(&[]).is_err());
    }

    #[test]
    fn the_wallets_texts_are_found_in_a_whole_page_in_either_writing() {
        let mut bytes = EXPORT.to_vec();
        bytes.extend([7u8; 200]);
        let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        let base64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
        let page = |text: &str| -> Vec<String> { format!("Oak spoon By The seller {text} Leave it").split_whitespace().map(str::to_owned).collect() };
        assert_eq!(of_kind(&page(&hex), EXPORT), std::slice::from_ref(&hex));
        assert_eq!(of_kind(&page(&format!("{base64} {hex}")), EXPORT), std::slice::from_ref(&hex), "the same one, written twice");
        assert_eq!(for_the_page(&hex), base64);
        assert!(of_kind(&page(&hex), PAYMENT).is_empty());
        assert!(only(vec![], "x").is_err() && only(vec![hex.clone(), base64], "x").is_err());
        assert_eq!([coins(0), coins(COIN / 1000), coins(12 * COIN)], ["0", "0.001", "12"]);
    }
}
